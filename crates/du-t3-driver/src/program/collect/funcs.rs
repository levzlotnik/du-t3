//! Phase 1 function collectors: standalone `zfn` modules, `_match_k` arms,
//! `_block_k` compute blocks, and `_struct_k` struct-literal carriers.

use std::collections::HashMap;

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;
use crate::program::types::{
    ArmDef, ComputeBlockDef, DuplicateArm, KernelDefs, StructLitDef, ZfnDef, ZfnKind,
};

use super::MetaMap;

/// Recursively collect a standalone `zfn` module and, for local modules,
/// its compute arms, `_block_k`, `_struct_k`, and nested `_match_k` children.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_zfn_tree<'tcx>(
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
                if let Some(sl) =
                    collect_struct_lit(tcx, kernel, sub_local, mod_id, iface_to_domain)
                {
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
            if let Some(sl) =
                collect_struct_lit(tcx, kernel, sub_local, parent_def, iface_to_domain)
            {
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
    kernel: &KernelDefs,
    mod_local: LocalDefId,
    parent_fn: DefId,
    iface_to_domain: &HashMap<DefId, DefId>,
) -> Option<StructLitDef<'tcx>> {
    for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if trait_ref.def_id == kernel.expr_trait {
            continue;
        }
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
