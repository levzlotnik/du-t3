//! Phase 1 collection: discover the kernel `DefId`s and walk every
//! `du_t3_core::Dtt::IsDtt` registration to build [`super::Program`].

#![allow(dead_code)]

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;

use super::Program;
use super::types::{
    ArmDef, ComputeBlockDef, CtorDef, DeclZfnDef, Domain, DuplicateArm, GateImpl, InferImpl,
    KernelDefs, StructItemDef, StructLitDef, ZenumDef, ZfnDef, ZfnKind, ZstructDef,
};

/// Parsed key-value fields from `pub const __DTT_META: &str = "k1=v1;k2=v2"`.
#[derive(Default, Debug)]
struct MetaMap {
    pairs: Vec<(String, String)>,
}

impl MetaMap {
    fn parse(raw: &str) -> Self {
        let mut pairs = Vec::new();
        for part in raw.split(';') {
            if let Some((k, v)) = part.split_once('=') {
                pairs.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        Self { pairs }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

/// Eagerly build the entire DTT program from `tcx`.
pub(super) fn collect_program<'tcx>(tcx: TyCtxt<'tcx>) -> Option<Program<'tcx>> {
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
            if let Some(z) = collect_zenum(tcx, &kernel, self_did, &ctor_infer_map) {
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
            if let Some(s) = collect_zstruct(tcx, self_did, &ctor_infer_map) {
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
            if let Some(d) = collect_decl_zfn(tcx, self_did) {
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
        collect_zfn_tree(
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
    let eval_trait = compat::find_child(tcx, root, "Eval")?.0;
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
    let expr_kind_pi_app = compat::find_child(tcx, ek_intro, "PiApp")?.0;
    let expr_kind_zfn = compat::find_child(tcx, ek_intro, "Zfn")?.0;
    let expr_kind_zfn_app = compat::find_child(tcx, ek_intro, "ZfnApp")?.0;
    let expr_kind_match_arm = compat::find_child(tcx, ek_intro, "MatchArm")?.0;
    let expr_kind_hole = compat::find_child(tcx, ek_intro, "Hole")?.0;

    Some(KernelDefs {
        kernel_crate,
        expr_trait,
        eval_trait,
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
        expr_kind_pi_app,
        expr_kind_zfn,
        expr_kind_zfn_app,
        expr_kind_match_arm,
        expr_kind_hole,
    })
}

/// Collect a `zenum` domain from its `formation::AsType` struct `DefId`.
fn collect_zenum(
    tcx: TyCtxt<'_>,
    _kernel: &KernelDefs,
    as_type: DefId,
    ctor_infer_map: &HashMap<DefId, DefId>,
) -> Option<ZenumDef> {
    let formation_mod = tcx.parent(as_type);
    let mod_id = tcx.parent(formation_mod);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let elim_mod = compat::find_child_mod(tcx, mod_id, "elim");
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));

    let indices: Vec<Symbol> = elim_mod
        .and_then(|em| compat::find_child(tcx, em, "HasElim").map(|(d, _)| d))
        .map(|he| {
            compat::assoc_items(tcx, he)
                .into_iter()
                .filter(|(n, _, kind)| {
                    matches!(kind, ty::AssocKind::Type { .. }) && n.as_str() != "Elim"
                })
                .map(|(n, _, _)| n)
                .collect()
        })
        .unwrap_or_default();

    let domain_param_count = tcx
        .generics_of(as_trait)
        .own_params
        .len()
        .saturating_sub(1);

    let mut ctors = Vec::new();
    for (name, did, kind) in compat::module_children(tcx, intro_mod) {
        if kind != DefKind::Struct || tcx.parent(did) != intro_mod {
            continue;
        }
        let infer_impl = ctor_infer_map.get(&did).copied();
        let param_count = tcx.generics_of(did).own_params.len();
        let coord_count = domain_param_count.min(param_count);
        ctors.push(CtorDef {
            name,
            def_id: did,
            infer_impl,
            param_count,
            coord_count,
        });
    }

    Some(ZenumDef {
        mod_id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        indices,
        ctors,
    })
}

/// Collect a `zstruct` domain from its `formation::AsType` struct `DefId`.
fn collect_zstruct(
    tcx: TyCtxt<'_>,
    as_type: DefId,
    ctor_infer_map: &HashMap<DefId, DefId>,
) -> Option<ZstructDef> {
    let formation_mod = tcx.parent(as_type);
    let mod_id = tcx.parent(formation_mod);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));
    let iface = compat::find_child(tcx, intro_mod, "Interface")?.0;
    let data = compat::find_child(tcx, intro_mod, "Data")?.0;
    let data_infer_impl = ctor_infer_map.get(&data).copied();

    let items = compat::assoc_items(tcx, iface)
        .into_iter()
        .map(|(name, def_id, kind)| StructItemDef {
            name,
            def_id,
            kind,
            has_default: compat::assoc_item_has_default(tcx, def_id),
        })
        .collect();

    Some(ZstructDef {
        mod_id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        iface,
        data,
        data_infer_impl,
        items,
    })
}

/// Collect a `decl zfn` domain from its `formation::AsType` struct `DefId`.
fn collect_decl_zfn(tcx: TyCtxt<'_>, as_type: DefId) -> Option<DeclZfnDef> {
    let formation_mod = tcx.parent(as_type);
    let mod_id = tcx.parent(formation_mod);
    let as_trait = compat::find_child(tcx, mod_id, "AsTrait")?.0;
    let intro_mod = compat::find_child_mod(tcx, mod_id, "intro")?;
    let gate = compat::find_child(tcx, formation_mod, "Gate").map(|(d, _)| d);
    let sealed = compat::find_child_mod(tcx, formation_mod, "seal")
        .and_then(|s| compat::find_child(tcx, s, "Sealed").map(|(d, _)| d));
    let iface = compat::find_child(tcx, intro_mod, "Interface")?.0;
    let lambda = compat::find_child(tcx, intro_mod, "Lambda")?.0;
    let input_trait = compat::find_child(tcx, mod_id, "Input").map(|(d, _)| d);
    let return_check = compat::find_child(tcx, mod_id, "ReturnCheck").map(|(d, _)| d);
    let can_call = compat::find_child(tcx, mod_id, "CanCall").map(|(d, _)| d);
    let out_assoc = can_call.and_then(|cc| {
        compat::assoc_items(tcx, cc)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });
    let call_alias = compat::find_child(tcx, mod_id, "Call").map(|(d, _)| d);

    Some(DeclZfnDef {
        mod_id,
        span: tcx.def_span(as_type),
        is_local: mod_id.is_local(),
        as_type,
        as_trait,
        gate,
        sealed,
        intro_mod,
        iface,
        lambda,
        input_trait,
        return_check,
        can_call,
        out_assoc,
        call_alias,
    })
}

/// Recursively collect a standalone `zfn` module and, for local modules,
/// its compute arms, `_block_k`, `_struct_k`, and nested `_match_k` children.
#[allow(clippy::too_many_arguments)]
fn collect_zfn_tree<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    mod_id: DefId,
    nested_parent: Option<(DefId, DefId, bool, String)>,
    root_fn: DefId,
    iface_to_domain: &HashMap<DefId, DefId>,
    functions: &mut HashMap<DefId, ZfnDef<'tcx>>,
    local_fn_order: &mut Vec<DefId>,
) {
    let name = tcx.item_name(mod_id);
    let span = tcx.def_span(mod_id);
    let is_local = mod_id.is_local();

    let meta = compat::read_local_meta_const(tcx, mod_id)
        .map(|s| MetaMap::parse(&s))
        .unwrap_or_default();
    let own_scrut_slot = meta
        .get("scrut_slot")
        .and_then(|v| v.parse::<usize>().ok());
    let is_expr_scrut = meta.get("mode") == Some("expr_scrut");
    let match_atbs: Vec<Symbol> = meta
        .get("atbs")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(Symbol::intern)
        .collect();

    let mut app_struct = compat::find_child(tcx, mod_id, "App").map(|(d, _)| d);
    let mut input_trait = compat::find_child(tcx, mod_id, "Input").map(|(d, _)| d);
    let mut eval_impl = None;
    let mut return_check_impl = None;
    let mut arm_check_trait = compat::find_child(tcx, mod_id, "ArmCheck").map(|(d, _)| d);
    let mut can_call = compat::find_child(tcx, mod_id, "CanCall").map(|(d, _)| d);
    let mut matcher_impl = None;
    let mut arm_input_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_eval_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_check_impls: HashMap<DefId, LocalDefId> = HashMap::new();
    let mut arm_infer_impls: HashMap<DefId, DefId> = HashMap::new();
    let mut blocks = Vec::new();
    let mut struct_lits = Vec::new();
    let mut child_matches = Vec::new();

    if let Some(local_mod) = mod_id.as_local() {
        for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
            if !tcx.impl_is_of_trait(impl_local) {
                continue;
            }
            let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
            let tr_did = trait_ref.def_id;
            let tr_name = tcx.item_name(tr_did);
            let self_ty = trait_ref.self_ty();

            if tr_name.as_str() == "CanCall" && tcx.parent(tr_did) == mod_id {
                can_call = Some(tr_did);
                continue;
            }

            let TyKind::Adt(self_adt, _) = self_ty.kind() else {
                continue;
            };
            let self_did = self_adt.did();
            let self_parent = tcx.parent(self_did);
            let self_name = tcx.item_name(self_did);

            if tr_did == kernel.eval_trait && self_parent == mod_id {
                if self_name.as_str() == "App" {
                    app_struct = Some(self_did);
                    eval_impl = Some(impl_local);
                } else if self_name.as_str().starts_with("Arm") {
                    arm_eval_impls
                        .entry(self_did)
                        .or_default()
                        .push(impl_local);
                }
                continue;
            }

            if tr_did == kernel.infer_type
                && self_parent == mod_id
                && self_name.as_str().starts_with("Arm")
            {
                arm_infer_impls.insert(self_did, impl_local.to_def_id());
                continue;
            }

            match tr_name.as_str() {
                "Input" if self_parent == mod_id => {
                    input_trait = Some(tr_did);
                    if self_name.as_str().starts_with("Arm") {
                        arm_input_impls
                            .entry(self_did)
                            .or_default()
                            .push(impl_local);
                    }
                }
                "_ReturnCheck" if self_parent == mod_id && self_name.as_str() == "App" => {
                    return_check_impl = Some(impl_local);
                }
                "ArmCheck" if self_parent == mod_id && self_name.as_str().starts_with("Arm") => {
                    arm_check_trait = Some(tr_did);
                    arm_check_impls.entry(self_did).or_insert(impl_local);
                }
                "Matcher" => matcher_impl = Some(impl_local),
                _ => {}
            }
        }

        for (sub_name, sub_local) in compat::local_submods_in_mod(tcx, local_mod) {
            let sub_str = sub_name.as_str();
            let sub_def = sub_local.to_def_id();
            if sub_str.starts_with("_match_") && !sub_str.ends_with("_check") {
                let sub_meta = compat::read_local_meta_const(tcx, sub_def)
                    .map(|s| MetaMap::parse(&s))
                    .unwrap_or_default();
                let child_expr = sub_meta.get("mode") == Some("expr_scrut");
                let scrut_text = sub_meta.get("scrut").unwrap_or("").to_string();
                child_matches.push(sub_def);
                collect_zfn_tree(
                    tcx,
                    kernel,
                    sub_def,
                    Some((root_fn, mod_id, child_expr, scrut_text)),
                    root_fn,
                    iface_to_domain,
                    functions,
                    local_fn_order,
                );
            } else if sub_str.starts_with("_block_") {
                if let Some(blk) = collect_block(tcx, sub_local, mod_id) {
                    blocks.push(blk);
                }
                collect_descendants(
                    tcx,
                    kernel,
                    sub_local,
                    root_fn,
                    iface_to_domain,
                    &mut blocks,
                    &mut struct_lits,
                    functions,
                    local_fn_order,
                );
            } else if sub_str.starts_with("_struct_") {
                if let Some(sl) = collect_struct_lit(tcx, sub_local, mod_id, iface_to_domain) {
                    struct_lits.push(sl);
                }
                collect_descendants(
                    tcx,
                    kernel,
                    sub_local,
                    root_fn,
                    iface_to_domain,
                    &mut blocks,
                    &mut struct_lits,
                    functions,
                    local_fn_order,
                );
            }
        }
    }

    let out_assoc = can_call.and_then(|cc| {
        compat::assoc_items(tcx, cc)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });
    let call_alias = compat::find_child(tcx, mod_id, "Call").map(|(d, _)| d);

    let scrut_name = if is_expr_scrut {
        "__Scrut".to_string()
    } else {
        meta.get("scrut").unwrap_or("").to_string()
    };
    let mut arms = Vec::new();
    let mut duplicate_arms = Vec::new();
    if let Some(mimpl) = matcher_impl {
        let ctor_assocs: Vec<(Symbol, DefId)> = compat::assoc_items(tcx, mimpl.to_def_id())
            .into_iter()
            .filter(|(n, _, kind)| {
                n.as_str() != "Motive" && matches!(kind, ty::AssocKind::Type { .. })
            })
            .map(|(n, d, _)| (n, d))
            .collect();
        for (ctor_name, _) in ctor_assocs {
            let Some((_, rhs_ty, _)) =
                compat::impl_assoc_type(tcx, mimpl.to_def_id(), ctor_name.as_str())
            else {
                continue;
            };
            let TyKind::Adt(rhs_adt, _) = rhs_ty.kind() else {
                continue;
            };
            let arm_struct = rhs_adt.did();
            let Some(inputs) = arm_input_impls.get(&arm_struct) else {
                continue;
            };
            let Some(&first_input) = inputs.first() else {
                continue;
            };
            let evals = arm_eval_impls
                .get(&arm_struct)
                .map(|v| v.as_slice())
                .unwrap_or(&[]);
            if let Some(&first_eval) = evals.first() {
                for dup in evals.iter().skip(1) {
                    duplicate_arms.push(DuplicateArm {
                        name: ctor_name,
                        first_span: tcx.def_span(first_eval),
                        span: tcx.def_span(*dup),
                    });
                }
            } else {
                for dup in inputs.iter().skip(1) {
                    duplicate_arms.push(DuplicateArm {
                        name: ctor_name,
                        first_span: tcx.def_span(first_input),
                        span: tcx.def_span(*dup),
                    });
                }
            }
            let scrut_ty = if scrut_name.is_empty() {
                None
            } else {
                compat::impl_assoc_type(tcx, first_input.to_def_id(), &scrut_name).map(|(_, t, _)| t)
            }
            .unwrap_or(rhs_ty);
            arms.push(ArmDef {
                name: ctor_name,
                arm_struct,
                span: tcx.def_span(first_input),
                scrut_ty,
                input_impl: first_input,
                eval_impl: evals.first().copied(),
                arm_check_impl: arm_check_impls.get(&arm_struct).copied(),
                infer_impl: arm_infer_impls.get(&arm_struct).copied(),
            });
        }
    }

    let mut scrut_dom = if let Some(mimpl) = matcher_impl {
        let matcher_trait = compat::impl_trait_ref(tcx, mimpl.to_def_id()).def_id;
        Some(tcx.parent(tcx.parent(matcher_trait)))
    } else {
        None
    };

    let mut scrut_slot = own_scrut_slot;
    if matcher_impl.is_none() {
        if own_scrut_slot.is_some() {
            for &child in &child_matches {
                if let Some(child_fn) = functions.get(&child) {
                    if child_fn.own_scrut_slot == own_scrut_slot && child_fn.scrut_dom.is_some() {
                        scrut_dom = child_fn.scrut_dom;
                        break;
                    }
                }
            }
        } else if let Some(&child) = child_matches.first() {
            if let Some(child_fn) = functions.get(&child) {
                scrut_dom = child_fn.scrut_dom;
                scrut_slot = child_fn.own_scrut_slot;
            }
        }
    }

    let (kind, match_owner) = match nested_parent {
        Some((parent, owner, is_expr_scrut, scrut_text)) => (
            ZfnKind::NestedMatch {
                parent,
                is_expr_scrut,
                scrut_text,
            },
            Some(owner),
        ),
        None => (ZfnKind::Standalone, None),
    };

    if is_local {
        local_fn_order.push(mod_id);
    }

    functions.insert(
        mod_id,
        ZfnDef {
            mod_id,
            name,
            span,
            is_local,
            kind,
            match_owner,
            scrut_slot,
            own_scrut_slot,
            scrut_dom,
            match_atbs,
            app_struct,
            input_trait,
            eval_impl,
            return_check_impl,
            arm_check_trait,
            can_call,
            out_assoc,
            call_alias,
            arms,
            duplicate_arms,
            matcher_impl,
            blocks,
            struct_lits,
            child_matches,
        },
    );
}

/// Recursively collect `_match_k`, `_block_k`, and `_struct_k` submodules that
/// are nested inside a `_block_k` / `_struct_k` module, attaching descendant
/// blocks and literals to the enclosing function node.
#[allow(clippy::too_many_arguments)]
fn collect_descendants<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    mod_local: LocalDefId,
    root_fn: DefId,
    iface_to_domain: &HashMap<DefId, DefId>,
    blocks: &mut Vec<ComputeBlockDef<'tcx>>,
    struct_lits: &mut Vec<StructLitDef<'tcx>>,
    functions: &mut HashMap<DefId, ZfnDef<'tcx>>,
    local_fn_order: &mut Vec<DefId>,
) {
    let parent_def = mod_local.to_def_id();
    for (sub_name, sub_local) in compat::local_submods_in_mod(tcx, mod_local) {
        let sub_str = sub_name.as_str();
        let sub_def = sub_local.to_def_id();
        if sub_str.starts_with("_match_") && !sub_str.ends_with("_check") {
            let sub_meta = compat::read_local_meta_const(tcx, sub_def)
                .map(|s| MetaMap::parse(&s))
                .unwrap_or_default();
            let child_expr = sub_meta.get("mode") == Some("expr_scrut");
            let scrut_text = sub_meta.get("scrut").unwrap_or("").to_string();
            collect_zfn_tree(
                tcx,
                kernel,
                sub_def,
                Some((root_fn, parent_def, child_expr, scrut_text)),
                root_fn,
                iface_to_domain,
                functions,
                local_fn_order,
            );
        } else if sub_str.starts_with("_block_") {
            if let Some(blk) = collect_block(tcx, sub_local, parent_def) {
                blocks.push(blk);
            }
            collect_descendants(
                tcx,
                kernel,
                sub_local,
                root_fn,
                iface_to_domain,
                blocks,
                struct_lits,
                functions,
                local_fn_order,
            );
        } else if sub_str.starts_with("_struct_") {
            if let Some(sl) = collect_struct_lit(tcx, sub_local, parent_def, iface_to_domain) {
                struct_lits.push(sl);
            }
            collect_descendants(
                tcx,
                kernel,
                sub_local,
                root_fn,
                iface_to_domain,
                blocks,
                struct_lits,
                functions,
                local_fn_order,
            );
        }
    }
}

/// Collect one `_block_k` compute block module.
fn collect_block<'tcx>(
    tcx: TyCtxt<'tcx>,
    mod_local: LocalDefId,
    parent_fn: DefId,
) -> Option<ComputeBlockDef<'tcx>> {
    let mod_def = mod_local.to_def_id();
    let compute_trait = compat::find_child(tcx, mod_def, "ComputeBlock")?.0;
    let meta = compat::read_local_meta_const(tcx, mod_def)
        .map(|s| MetaMap::parse(&s))
        .unwrap_or_default();
    let let_names: Vec<Symbol> = meta
        .get("lets")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(Symbol::intern)
        .collect();

    for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if trait_ref.def_id != compute_trait {
            continue;
        }
        let carrier_args = match trait_ref.self_ty().kind() {
            TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
            _ => &[],
        };
        return Some(ComputeBlockDef {
            mod_id: mod_local,
            parent_fn,
            span: tcx.def_span(mod_local),
            compute_trait,
            impl_def_id: impl_local,
            carrier_args,
            let_names,
        });
    }
    None
}

/// Collect one `_struct_k` struct-literal module.
fn collect_struct_lit<'tcx>(
    tcx: TyCtxt<'tcx>,
    mod_local: LocalDefId,
    parent_fn: DefId,
    iface_to_domain: &HashMap<DefId, DefId>,
) -> Option<StructLitDef<'tcx>> {
    for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        let target_dom = iface_to_domain.get(&trait_ref.def_id).copied();
        let carrier_args = match trait_ref.self_ty().kind() {
            TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
            _ => &[],
        };
        return Some(StructLitDef {
            mod_id: mod_local,
            parent_fn,
            span: tcx.def_span(mod_local),
            target_dom,
            iface_trait_ref: trait_ref,
            impl_def_id: impl_local,
            carrier_args,
        });
    }
    None
}
