//! Phase 1 collection: discover the kernel `DefId`s and walk every
//! `du_t3_core::Dtt::IsDtt` registration to build [`super::Program`].

#![allow(dead_code)]

mod attachments;
mod domains;
mod funcs;

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{TyCtxt, TyKind};

use crate::compat;

use super::Program;
use super::types::{Domain, GateImpl, InferImpl, KernelDefs, ZfnDef};

/// Parsed key-value fields from `pub const __DTT_META: &str = "k1=v1;k2=v2"`.
#[derive(Default, Debug)]
pub(super) struct MetaMap {
    pairs: Vec<(String, String)>,
}

impl MetaMap {
    /// Parse a semicolon-delimited `key=value` metadata string.
    pub(super) fn parse(raw: &str) -> Self {
        let mut pairs = Vec::new();
        for part in raw.split(';') {
            if let Some((k, v)) = part.split_once('=') {
                pairs.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        Self { pairs }
    }

    /// Look up `key` in the parsed metadata pairs.
    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Eagerly build the entire DTT program from `tcx`.
pub(in crate::program) fn collect_program<'tcx>(tcx: TyCtxt<'tcx>) -> Option<Program<'tcx>> {
    let kernel = discover_kernel(tcx)?;

    let mut domains: HashMap<DefId, Domain> = HashMap::new();
    let mut as_type_to_domain: HashMap<DefId, DefId> = HashMap::new();
    let mut as_trait_to_domain: HashMap<DefId, DefId> = HashMap::new();
    let mut gate_to_domain: HashMap<DefId, DefId> = HashMap::new();
    let mut iface_to_domain: HashMap<DefId, DefId> = HashMap::new();
    let mut ctor_to_domain: HashMap<DefId, (DefId, usize)> = HashMap::new();

    let mut top_zfn_mods: Vec<DefId> = Vec::new();

    let mut infer_type_impls = Vec::new();
    let mut ctor_infer_map: HashMap<DefId, DefId> = HashMap::new();
    for impl_id in tcx.all_impls(kernel.infer_type) {
        let trait_ref = compat::impl_trait_ref(tcx, impl_id);
        let target_ty = compat::impl_assoc_type(tcx, impl_id, "Type").map(|(_, ty, _)| ty);
        if let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() {
            ctor_infer_map.entry(self_adt.did()).or_insert(impl_id);
        }
        infer_type_impls.push(InferImpl {
            impl_def_id: impl_id,
            is_local: impl_id.is_local(),
            self_ty: trait_ref.self_ty(),
            target_ty,
            span: tcx.def_span(impl_id),
        });
    }

    for impl_id in tcx.all_impls(kernel.is_dtt) {
        let trait_ref = compat::impl_trait_ref(tcx, impl_id);
        let self_ty = trait_ref.self_ty();
        let Some(kind_ty) = trait_ref.args.types().nth(1) else {
            continue;
        };
        let TyKind::Adt(kind_adt, _) = kind_ty.kind() else {
            continue;
        };
        let TyKind::Adt(self_adt, _) = self_ty.kind() else {
            continue;
        };
        let kind_did = kind_adt.did();
        let self_did = self_adt.did();

        if kind_did == kernel.kind_zenum {
            if let Some(z) = domains::collect_zenum(tcx, &kernel, self_did, &ctor_infer_map) {
                let mod_id = z.mod_id;
                as_type_to_domain.insert(z.as_type, mod_id);
                as_trait_to_domain.insert(z.as_trait, mod_id);
                if let Some(g) = z.gate {
                    gate_to_domain.insert(g, mod_id);
                }
                if let Some(s) = z.sealed {
                    gate_to_domain.insert(s, mod_id);
                }
                for (idx, c) in z.ctors.iter().enumerate() {
                    ctor_to_domain.insert(c.def_id, (mod_id, idx));
                }
                domains.insert(mod_id, Domain::Zenum(z));
            }
        } else if kind_did == kernel.kind_zstruct {
            if let Some(s) = domains::collect_zstruct(tcx, self_did, &ctor_infer_map) {
                let mod_id = s.mod_id;
                as_type_to_domain.insert(s.as_type, mod_id);
                as_trait_to_domain.insert(s.as_trait, mod_id);
                if let Some(g) = s.gate {
                    gate_to_domain.insert(g, mod_id);
                }
                if let Some(se) = s.sealed {
                    gate_to_domain.insert(se, mod_id);
                }
                iface_to_domain.insert(s.iface, mod_id);
                ctor_to_domain.insert(s.data, (mod_id, 0));
                domains.insert(mod_id, Domain::Zstruct(s));
            }
        } else if kind_did == kernel.kind_decl_zfn {
            if let Some(d) = domains::collect_decl_zfn(tcx, self_did) {
                let mod_id = d.mod_id;
                as_type_to_domain.insert(d.as_type, mod_id);
                as_trait_to_domain.insert(d.as_trait, mod_id);
                if let Some(g) = d.gate {
                    gate_to_domain.insert(g, mod_id);
                }
                if let Some(se) = d.sealed {
                    gate_to_domain.insert(se, mod_id);
                }
                iface_to_domain.insert(d.iface, mod_id);
                domains.insert(mod_id, Domain::DeclZfn(d));
            }
        } else if kind_did == kernel.kind_zfn {
            let fn_mod = tcx.parent(self_did);
            if tcx.def_kind(fn_mod) == DefKind::Mod {
                top_zfn_mods.push(fn_mod);
            }
        }
    }

    let mut functions: HashMap<DefId, ZfnDef<'tcx>> = HashMap::new();
    let mut local_fn_order: Vec<DefId> = Vec::new();

    top_zfn_mods.sort_by_key(|did| (did.is_local(), tcx.def_span(*did).lo()));
    top_zfn_mods.dedup();

    for fn_mod in top_zfn_mods {
        funcs::collect_zfn_tree(
            tcx,
            &kernel,
            fn_mod,
            None,
            fn_mod,
            &iface_to_domain,
            &mut functions,
            &mut local_fn_order,
        );
    }

    let mut local_gate_impls = Vec::new();
    for item_id in tcx.hir_crate_items(()).free_items() {
        let impl_local = item_id.owner_id.def_id;
        if !matches!(tcx.def_kind(impl_local), DefKind::Impl { .. }) {
            continue;
        }
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if let Some(&dom_id) = gate_to_domain.get(&trait_ref.def_id) {
            local_gate_impls.push(GateImpl {
                impl_def_id: impl_local,
                dom_id,
                self_ty: trait_ref.self_ty(),
                span: tcx.def_span(impl_local),
            });
        }
    }

    let attachments =
        attachments::collect_attachments(tcx, &kernel, &domains, &as_type_to_domain);

    Some(Program {
        kernel,
        domains,
        as_type_to_domain,
        as_trait_to_domain,
        gate_to_domain,
        iface_to_domain,
        ctor_to_domain,
        functions,
        local_fn_order,
        infer_type_impls,
        local_gate_impls,
        attachments,
    })
}

/// Locate the kernel crate and all fixed kernel/meta `DefId`s. The kernel
/// lives in `du_t3_core`; the `du_t3` facade re-exports every kernel item, so
/// it serves as a fallback for compilations that link only the facade.
fn discover_kernel(tcx: TyCtxt<'_>) -> Option<KernelDefs> {
    let kernel_crate =
        compat::find_crate(tcx, "du_t3_core").or_else(|| compat::find_crate(tcx, "du_t3"))?;
    let root = kernel_crate.as_def_id();

    let expr_trait = compat::find_child(tcx, root, "Expr")?.0;
    let expr_kind_assoc = compat::assoc_items(tcx, expr_trait)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "__DttExprKind")?
        .1;
    let eval_trait = compat::find_child(tcx, root, "Eval")?.0;
    let eval_out_assoc = compat::assoc_items(tcx, eval_trait)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "__DttEvalOut")?
        .1;
    let is_def_eq = compat::find_child(tcx, root, "IsDefEq")?.0;
    let type_trait = compat::find_child(tcx, root, "Type")?.0;
    let infer_type = compat::find_child(tcx, root, "InferType")?.0;
    let type_check = compat::find_child(tcx, root, "TypeCheck")?.0;

    let meta_mod = compat::find_child_mod(tcx, root, "Dtt")?;
    let is_dtt = compat::find_child(tcx, meta_mod, "IsDtt")?.0;
    let is_dtt_term = compat::find_child(tcx, meta_mod, "IsDttTerm")?.0;

    let meta_kind_mod = compat::find_child_mod(tcx, meta_mod, "MetaKind")?;
    let mk_intro = compat::find_child_mod(tcx, meta_kind_mod, "intro")?;
    let kind_zenum = compat::find_child(tcx, mk_intro, "Zenum")?.0;
    let kind_zstruct = compat::find_child(tcx, mk_intro, "Zstruct")?.0;
    let kind_decl_zfn = compat::find_child(tcx, mk_intro, "DeclZfn")?.0;
    let kind_zfn = compat::find_child(tcx, mk_intro, "Zfn")?.0;

    let expr_kind_mod = compat::find_child_mod(tcx, meta_mod, "ExprKind")?;
    let ek_intro = compat::find_child_mod(tcx, expr_kind_mod, "intro")?;
    let expr_kind_zenum = compat::find_child(tcx, ek_intro, "Zenum")?.0;
    let expr_kind_zenum_ctor = compat::find_child(tcx, ek_intro, "ZenumCtor")?.0;
    let expr_kind_zstruct = compat::find_child(tcx, ek_intro, "Zstruct")?.0;
    let expr_kind_zstruct_data = compat::find_child(tcx, ek_intro, "ZstructData")?.0;
    let expr_kind_pi = compat::find_child(tcx, ek_intro, "Pi")?.0;
    let expr_kind_pi_lambda = compat::find_child(tcx, ek_intro, "PiLambda")?.0;
    let expr_kind_zfn = compat::find_child(tcx, ek_intro, "Zfn")?.0;
    let expr_kind_zfn_app = compat::find_child(tcx, ek_intro, "ZfnApp")?.0;
    let expr_kind_pi_app = compat::find_child(tcx, ek_intro, "PiApp")?.0;
    let expr_kind_pi_adapter = compat::find_child(tcx, ek_intro, "PiAdapter")?.0;
    let expr_kind_motive = compat::find_child(tcx, ek_intro, "Motive")?.0;
    let expr_kind_matcher = compat::find_child(tcx, ek_intro, "Matcher")?.0;
    let expr_kind_match_arm = compat::find_child(tcx, ek_intro, "MatchArm")?.0;
    let expr_kind_struct_carrier = compat::find_child(tcx, ek_intro, "StructCarrier")?.0;
    let expr_kind_block = compat::find_child(tcx, ek_intro, "Block")?.0;
    let expr_kind_internal_type = compat::find_child(tcx, ek_intro, "InternalType")?.0;
    let expr_kind_hole = compat::find_child(tcx, ek_intro, "Hole")?.0;

    Some(KernelDefs {
        kernel_crate,
        expr_trait,
        expr_kind_assoc,
        eval_trait,
        eval_out_assoc,
        is_def_eq,
        type_trait,
        infer_type,
        type_check,
        is_dtt,
        is_dtt_term,
        kind_zenum,
        kind_zstruct,
        kind_decl_zfn,
        kind_zfn,
        expr_kind_zenum,
        expr_kind_zenum_ctor,
        expr_kind_zstruct,
        expr_kind_zstruct_data,
        expr_kind_pi,
        expr_kind_pi_lambda,
        expr_kind_zfn,
        expr_kind_zfn_app,
        expr_kind_pi_app,
        expr_kind_pi_adapter,
        expr_kind_motive,
        expr_kind_matcher,
        expr_kind_match_arm,
        expr_kind_struct_carrier,
        expr_kind_block,
        expr_kind_internal_type,
        expr_kind_hole,
    })
}
