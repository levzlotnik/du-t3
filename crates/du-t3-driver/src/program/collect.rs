//! Phase 1 collection: discover the kernel `DefId`s and walk every
//! `du_t3_core::Dtt::IsDtt` registration to build [`super::Program`].

#![allow(dead_code)]

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;

use super::types::{
    ClauseDef, ComputeBlockDef, CtorDef, DeclZfnDef, Domain, GateImpl, InferImpl, KernelDefs,
    StructItemDef, StructLitDef, ZenumDef, ZfnDef, ZfnKind, ZstructDef,
};
use super::Program;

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

    let mut top_zfn_mods: Vec<(DefId, bool)> = Vec::new();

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
                let is_as_sig = if fn_mod.is_local() {
                    compat::read_local_meta_const(tcx, fn_mod)
                        .map(|s| MetaMap::parse(&s).get("kind") == Some("zfn_as"))
                        .unwrap_or(false)
                } else {
                    compat::find_child(tcx, fn_mod, "AsTerm").is_some()
                };
                top_zfn_mods.push((fn_mod, is_as_sig));
            }
        }
    }

    let mut functions: HashMap<DefId, ZfnDef<'tcx>> = HashMap::new();
    let mut local_fn_order: Vec<DefId> = Vec::new();

    top_zfn_mods.sort_by_key(|(did, _)| (did.is_local(), tcx.def_span(*did).lo()));

    for (fn_mod, is_as_sig) in top_zfn_mods {
        collect_zfn_tree(
            tcx,
            fn_mod,
            is_as_sig,
            None,
            &domains,
            &as_type_to_domain,
            &as_trait_to_domain,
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
    let kernel_crate = compat::find_crate(tcx, "du_t3_core")
        .or_else(|| compat::find_crate(tcx, "du_t3"))?;
    let root = kernel_crate.as_def_id();

    let type_trait = compat::find_child(tcx, root, "Type")?.0;
    let infer_type = compat::find_child(tcx, root, "InferType")?.0;
    let type_check = compat::find_child(tcx, root, "TypeCheck")?.0;
    let assert_eq = compat::find_child(tcx, root, "AssertEq")?.0;

    let meta_mod = compat::find_child_mod(tcx, root, "Dtt")?;
    let is_dtt = compat::find_child(tcx, meta_mod, "IsDtt")?.0;
    let is_dtt_term = compat::find_child(tcx, meta_mod, "IsDttTerm")?.0;

    let meta_kind_mod = compat::find_child_mod(tcx, meta_mod, "MetaKind")?;
    let mk_intro = compat::find_child_mod(tcx, meta_kind_mod, "intro")?;
    let kind_zenum = compat::find_child(tcx, mk_intro, "Zenum")?.0;
    let kind_zstruct = compat::find_child(tcx, mk_intro, "Zstruct")?.0;
    let kind_decl_zfn = compat::find_child(tcx, mk_intro, "DeclZfn")?.0;
    let kind_zfn = compat::find_child(tcx, mk_intro, "Zfn")?.0;

    Some(KernelDefs {
        kernel_crate,
        type_trait,
        infer_type,
        type_check,
        assert_eq,
        is_dtt,
        is_dtt_term,
        kind_zenum,
        kind_zstruct,
        kind_decl_zfn,
        kind_zfn,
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
    let eval_trait = compat::find_child(tcx, mod_id, "Eval").map(|(d, _)| d);
    let out_assoc = eval_trait.and_then(|ev| {
        compat::assoc_items(tcx, ev)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });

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
        eval_trait,
        out_assoc,
    })
}

/// Recursively collect a `zfn` / `zfn as Sig` module and (when local) its
/// clauses, `_block_k`, `_struct_k`, and nested `_match_k` child modules.
#[allow(clippy::too_many_arguments)]
fn collect_zfn_tree<'tcx>(
    tcx: TyCtxt<'tcx>,
    mod_id: DefId,
    is_as_sig: bool,
    nested_parent: Option<(DefId, bool, String)>,
    domains: &HashMap<DefId, Domain>,
    as_type_to_domain: &HashMap<DefId, DefId>,
    as_trait_to_domain: &HashMap<DefId, DefId>,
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
    let scrut_slot = meta
        .get("scrut_slot")
        .and_then(|v| v.parse::<usize>().ok());
    let match_atbs: Vec<Symbol> = meta
        .get("atbs")
        .unwrap_or("")
        .split(',')
        .filter(|s| !s.is_empty())
        .map(Symbol::intern)
        .collect();

    let mut eval_trait = compat::find_child(tcx, mod_id, "Eval").map(|(d, _)| d);
    let body_struct = compat::find_child(tcx, mod_id, "Body").map(|(d, _)| d);

    let mut sig_mod: Option<DefId> = None;
    let mut clauses = Vec::new();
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

            if is_as_sig && tr_name.as_str() == "Interface" {
                if let Some(&dom_id) = iface_to_domain.get(&tr_did) {
                    sig_mod = Some(dom_id);
                    if let Some(Domain::DeclZfn(d)) = domains.get(&dom_id) {
                        if eval_trait.is_none() {
                            eval_trait = d.eval_trait;
                        }
                    }
                }
                continue;
            }

            if tr_name.as_str() != "Eval" {
                continue;
            }

            if eval_trait.is_none() {
                eval_trait = Some(tr_did);
            }

            let eval_args = if trait_ref.args.len() > 1 {
                compat::term_args(&trait_ref.args.as_slice()[1..])
            } else {
                &[]
            };

            let out = compat::impl_assoc_type(tcx, impl_local.to_def_id(), "Out")
                .map(|(_, ty, sp)| (ty, sp));
            clauses.push(ClauseDef {
                impl_def_id: impl_local,
                span: tcx.def_span(impl_local),
                eval_args,
                out,
            });
        }

        for (sub_name, sub_local) in compat::local_submods_in_mod(tcx, local_mod) {
            let sub_str = sub_name.as_str();
            let sub_def = sub_local.to_def_id();
            if sub_str.starts_with("_match_") && !sub_str.ends_with("_check") {
                let sub_meta = compat::read_local_meta_const(tcx, sub_def)
                    .map(|s| MetaMap::parse(&s))
                    .unwrap_or_default();
                let is_expr_scrut = sub_meta.get("mode") == Some("expr_scrut");
                let scrut_text = sub_meta.get("scrut").unwrap_or("").to_string();
                child_matches.push(sub_def);
                collect_zfn_tree(
                    tcx,
                    sub_def,
                    false,
                    Some((mod_id, is_expr_scrut, scrut_text)),
                    domains,
                    as_type_to_domain,
                    as_trait_to_domain,
                    iface_to_domain,
                    functions,
                    local_fn_order,
                );
            } else if sub_str.starts_with("_block_") {
                if let Some(blk) = collect_block(tcx, sub_local, mod_id) {
                    blocks.push(blk);
                }
            } else if sub_str.starts_with("_struct_") {
                if let Some(sl) = collect_struct_lit(tcx, sub_local, mod_id, iface_to_domain) {
                    struct_lits.push(sl);
                }
            }
        }
    }

    let out_assoc = eval_trait.and_then(|ev| {
        compat::assoc_items(tcx, ev)
            .into_iter()
            .find(|(n, _, _)| n.as_str() == "Out")
            .map(|(_, d, _)| d)
    });

    let scrut_dom = scrut_slot.and_then(|slot| {
        let ev_did = eval_trait?;
        resolve_slot_domain(tcx, ev_did, slot, as_type_to_domain, as_trait_to_domain)
    });

    let kind = match nested_parent {
        Some((parent, is_expr_scrut, scrut_text)) => ZfnKind::NestedMatch {
            parent,
            is_expr_scrut,
            scrut_text,
        },
        None if is_as_sig => ZfnKind::ImplOf { sig_mod },
        None => ZfnKind::Standalone,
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
            scrut_slot,
            scrut_dom,
            match_atbs,
            body_struct,
            eval_trait,
            out_assoc,
            clauses,
            blocks,
            struct_lits,
            child_matches,
        },
    );
}

/// Resolve the DTT domain module `DefId` of argument `slot` on `Eval<A0, ...>`
/// (where `Self` is generic param index 0, so argument `slot` is param index
/// `slot + 1`).
fn resolve_slot_domain(
    tcx: TyCtxt<'_>,
    eval_did: DefId,
    slot: usize,
    as_type_to_domain: &HashMap<DefId, DefId>,
    as_trait_to_domain: &HashMap<DefId, DefId>,
) -> Option<DefId> {
    let lifetime_count = tcx
        .generics_of(eval_did)
        .own_params
        .iter()
        .filter(|p| matches!(p.kind, ty::GenericParamDefKind::Lifetime))
        .count();
    let target_param_idx = 1 + lifetime_count + slot;
    for (clause, _) in compat::predicates_of(tcx, eval_did) {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        let TyKind::Param(p) = tp.self_ty().kind() else {
            continue;
        };
        if p.index as usize != target_param_idx {
            continue;
        }
        if let Some(&dom) = as_trait_to_domain.get(&tp.def_id()) {
            return Some(dom);
        }
        if tcx.item_name(tp.def_id()).as_str() == "TypeCheck" {
            if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                if let TyKind::Adt(adt, _) = arg_ty.kind() {
                    if let Some(&dom) = as_type_to_domain.get(&adt.did()) {
                        return Some(dom);
                    }
                }
            }
        }
    }
    None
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
