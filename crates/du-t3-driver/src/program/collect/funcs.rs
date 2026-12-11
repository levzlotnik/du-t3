//! Phase 1 collectors for standalone `zfn`s, `_match_k` captures, `_block_k`
//! compute blocks, and `_struct_k` struct literals — all driven directly by
//! `tcx` queries and decoded [`crate::program::ExprKind`] trees with zero
//! string metadata.

use std::collections::{HashMap, HashSet};

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;
use crate::program::ids::{
    BlockId, DomainId, MatchId, MatchOwner, MatchScrut, StructLitId, ZfnBody, ZfnId, ZstructId,
};
use crate::program::types::{
    ArmDef, BlockDef, DuplicateArm, KernelDefs, MatchDef, StructLitDef, ZfnDef,
};

/// Collect one standalone `zfn` module (local or upstream).
pub(super) fn collect_zfn(
    tcx: TyCtxt<'_>,
    kernel: &KernelDefs,
    id: ZfnId,
    as_term: DefId,
) -> ZfnDef {
    let mod_id = id.0;
    let name = tcx.item_name(mod_id);
    let span = tcx.def_span(mod_id);
    let is_local = mod_id.is_local();

    let mut app_struct = compat::find_child(tcx, mod_id, "App").map(|(d, _)| d);
    let mut can_call = compat::find_child(tcx, mod_id, "CanCall").map(|(d, _)| d);
    let mut eval_impl = None;
    let mut return_check_impl = None;

    if let Some(local_mod) = mod_id.as_local() {
        for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
            if !tcx.impl_is_of_trait(impl_local) {
                continue;
            }
            let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
            let tr_did = trait_ref.def_id;
            let tr_name = tcx.item_name(tr_did);
            if tr_name.as_str() == "CanCall" && tcx.parent(tr_did) == mod_id {
                can_call = Some(tr_did);
                continue;
            }
            let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() else {
                continue;
            };
            let self_did = self_adt.did();
            if tcx.parent(self_did) != mod_id || tcx.item_name(self_did).as_str() != "App" {
                continue;
            }
            app_struct = Some(self_did);
            if tr_did == kernel.eval_trait {
                eval_impl = Some(impl_local);
            } else if tr_name.as_str() == "_ReturnCheck" && tcx.parent(tr_did) == mod_id {
                return_check_impl = Some(impl_local);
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

    let body = ZfnBody::Direct {
        eval_impl,
        return_check_impl,
    };

    ZfnDef {
        id,
        name,
        span,
        is_local,
        as_term,
        app_struct,
        can_call,
        out_assoc,
        call_alias,
        body,
        matches: Vec::new(),
        blocks: Vec::new(),
        struct_lits: Vec::new(),
        holes: Vec::new(),
    }
}

/// Inspect a standalone `zfn`'s `eval_impl` `type __DttEvalOut` to detect if it
/// delegates directly to a top-level parameter `_match_0` module:
/// `<<Scrut as Dom::HasElim<...>>::Elim<_match_0::Matcher<...>> as Eval>::__DttEvalOut`.
pub(super) fn detect_top_match<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    zfn: &ZfnDef,
    known_matches: &HashMap<MatchId, MatchDef<'tcx>>,
) -> Option<MatchId> {
    let ZfnBody::Direct {
        eval_impl: Some(eval_local),
        return_check_impl: None,
    } = zfn.body
    else {
        return None;
    };
    let (_, out_ty, _) = compat::impl_assoc_type(tcx, eval_local.to_def_id(), "__DttEvalOut")?;
    let (assoc_did, inner_ty) = compat::as_projection(out_ty)?;
    if assoc_did != kernel.eval_out_assoc {
        return None;
    }
    let (match_mod, _) = extract_elim_matcher(tcx, inner_ty)?;
    let mid = MatchId(match_mod);
    if tcx.parent(match_mod) == zfn.id.0 && known_matches.contains_key(&mid) {
        Some(mid)
    } else {
        None
    }
}

/// Extract `(match_mod_def_id, scrut_ty)` from an eliminator projection
/// `<Scrut as Dom::HasElim<...>>::Elim<_match_k::Matcher<...>>`.
pub(super) fn extract_elim_matcher<'tcx>(
    tcx: TyCtxt<'tcx>,
    ty: Ty<'tcx>,
) -> Option<(DefId, Ty<'tcx>)> {
    let TyKind::Alias(_, alias) = ty.kind() else {
        return None;
    };
    let ty::AliasTyKind::Projection { def_id: elim_assoc } = alias.kind else {
        return None;
    };
    if tcx.item_name(elim_assoc).as_str() != "Elim" {
        return None;
    }
    let matcher_ty = alias.args.types().last()?;
    let TyKind::Adt(matcher_adt, _) = matcher_ty.kind() else {
        return None;
    };
    if tcx.item_name(matcher_adt.did()).as_str() != "Matcher" {
        return None;
    }
    Some((tcx.parent(matcher_adt.did()), alias.self_ty()))
}

/// Collect one local `_match_k` capture module directly from `tcx`.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_match<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    id: MatchId,
    matcher_struct: DefId,
    root_fn: ZfnId,
    owner: MatchOwner,
    scrut_dom: DomainId,
) -> Option<MatchDef<'tcx>> {
    let mod_id = id.0;
    let local_mod = mod_id.as_local()?;
    let name = tcx.item_name(mod_id);
    let span = tcx.def_span(mod_id);

    let mut input_trait = compat::find_child(tcx, mod_id, "Input").map(|(d, _)| d);
    let mut arm_check_trait = compat::find_child(tcx, mod_id, "ArmCheck").map(|(d, _)| d);
    let mut matcher_impl = None;
    let mut motive_impl = None;
    let mut arm_input_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_eval_impls: HashMap<DefId, Vec<LocalDefId>> = HashMap::new();
    let mut arm_check_impls: HashMap<DefId, LocalDefId> = HashMap::new();
    let mut arm_infer_impls: HashMap<DefId, DefId> = HashMap::new();

    for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        let tr_did = trait_ref.def_id;
        let tr_name = tcx.item_name(tr_did);
        let TyKind::Adt(self_adt, _) = trait_ref.self_ty().kind() else {
            continue;
        };
        let self_did = self_adt.did();
        let self_parent = tcx.parent(self_did);
        let self_name = tcx.item_name(self_did);

        if tr_did == kernel.eval_trait
            && self_parent == mod_id
            && self_name.as_str().starts_with("Arm")
        {
            arm_eval_impls
                .entry(self_did)
                .or_default()
                .push(impl_local);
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
            "ArmCheck" if self_parent == mod_id && self_name.as_str().starts_with("Arm") => {
                arm_check_trait = Some(tr_did);
                arm_check_impls.entry(self_did).or_insert(impl_local);
            }
            "Motive" if self_parent == mod_id && self_name.as_str() == "Motive" => {
                motive_impl = Some(impl_local);
            }
            "Matcher" if self_did == matcher_struct => {
                matcher_impl = Some(impl_local);
            }
            _ => {}
        }
    }

    let match_atbs: Vec<Symbol> = motive_impl
        .map(|mimpl| {
            compat::assoc_items(tcx, mimpl.to_def_id())
                .into_iter()
                .filter(|(n, _, kind)| {
                    matches!(kind, ty::AssocKind::Type { .. }) && n.as_str() != "At"
                })
                .map(|(n, _, _)| n)
                .collect()
        })
        .unwrap_or_default();

    let scrut = recover_match_scrut(tcx, input_trait, matcher_struct);
    let scrut_input_name = scrut.input_name();

    let mut arms = Vec::new();
    let mut duplicate_arms = Vec::new();
    if let Some(mimpl) = matcher_impl {
        let ctor_assocs: Vec<Symbol> = compat::assoc_items(tcx, mimpl.to_def_id())
            .into_iter()
            .filter(|(n, _, kind)| {
                n.as_str() != "Motive" && matches!(kind, ty::AssocKind::Type { .. })
            })
            .map(|(n, _, _)| n)
            .collect();
        for ctor_name in ctor_assocs {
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
            let scrut_ty =
                compat::impl_assoc_type(tcx, first_input.to_def_id(), scrut_input_name.as_str())
                    .map(|(_, t, _)| t)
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

    Some(MatchDef {
        id,
        name,
        span,
        is_local: true,
        root_fn,
        owner,
        is_top_match: false,
        scrut_dom,
        scrut,
        match_atbs,
        input_trait,
        arm_check_trait,
        matcher_impl,
        arms,
        duplicate_arms,
    })
}

/// Recover [`MatchScrut`] purely from `_match_k::Input`'s associated types
/// minus `_match_k::Matcher`'s non-lifetime capture parameter names.
fn recover_match_scrut<'tcx>(
    tcx: TyCtxt<'tcx>,
    input_trait: Option<DefId>,
    matcher_struct: DefId,
) -> MatchScrut<'tcx> {
    let cap_names: HashSet<Symbol> = tcx
        .generics_of(matcher_struct)
        .own_params
        .iter()
        .filter(|p| !matches!(p.kind, ty::GenericParamDefKind::Lifetime))
        .map(|p| p.name)
        .collect();

    if let Some(input) = input_trait {
        let input_types: Vec<Symbol> = compat::assoc_items(tcx, input)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .map(|(n, _, _)| n)
            .collect();
        for (slot, name) in input_types.iter().enumerate() {
            if !cap_names.contains(name) {
                return if name.as_str() == "__Scrut" {
                    MatchScrut::Expr {
                        slot,
                        scrut_ty: None,
                    }
                } else {
                    MatchScrut::Param { slot, name: *name }
                };
            }
        }
    }
    MatchScrut::Expr {
        slot: cap_names.len(),
        scrut_ty: None,
    }
}

/// Collect one local `_block_k` compute block directly from `tcx`, recovering
/// ordered `let_names` from `tcx.associated_items(ComputeBlock)`.
pub(super) fn collect_block<'tcx>(
    tcx: TyCtxt<'tcx>,
    id: BlockId,
    owner_fn: ZfnId,
) -> Option<BlockDef<'tcx>> {
    let mod_def = id.0;
    let mod_local = mod_def.as_local()?;
    let compute_trait = compat::find_child(tcx, mod_def, "ComputeBlock")?.0;
    let let_names: Vec<Symbol> = compat::assoc_items(tcx, compute_trait)
        .into_iter()
        .filter(|(n, _, kind)| {
            matches!(kind, ty::AssocKind::Type { .. }) && n.as_str() != "__Return"
        })
        .map(|(n, _, _)| n)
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
        return Some(BlockDef {
            id,
            owner_fn,
            span: tcx.def_span(mod_local),
            compute_trait,
            impl_def_id: impl_local,
            carrier_args,
            let_names,
        });
    }
    None
}

/// Collect one local `_struct_k` struct-literal module directly from `tcx`
/// with its typed target `ZstructId` from `Dtt::ExprKind::StructCarrier`.
pub(super) fn collect_struct_lit<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    id: StructLitId,
    owner_fn: ZfnId,
    target_dom: ZstructId,
) -> Option<StructLitDef<'tcx>> {
    let mod_local = id.0.as_local()?;
    for impl_local in compat::local_impls_in_mod(tcx, mod_local) {
        if !tcx.impl_is_of_trait(impl_local) {
            continue;
        }
        let trait_ref = compat::impl_trait_ref(tcx, impl_local.to_def_id());
        if trait_ref.def_id == kernel.expr_trait {
            continue;
        }
        let carrier_args = match trait_ref.self_ty().kind() {
            TyKind::Adt(_, args) => compat::term_args(args.as_slice()),
            _ => &[],
        };
        return Some(StructLitDef {
            id,
            owner_fn,
            span: tcx.def_span(mod_local),
            target_dom,
            iface_trait_ref: trait_ref,
            impl_def_id: impl_local,
            carrier_args,
        });
    }
    None
}
