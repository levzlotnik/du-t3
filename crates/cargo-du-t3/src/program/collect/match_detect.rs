//! Eliminator-projection peeling and top-level match detection helpers.

use std::collections::HashMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};

use crate::compat;
use crate::program::ids::{DomainId, MatchId, ZenumId, ZfnBody, ZfnId};
use crate::program::types::{KernelDefs, ZfnDef};

/// Peel `Eval<X>`, `__LocalEval<...>`, `LargeInfer::__DttUnwrap`, and
/// `BelowPairProj::Fst` wrappers around a match eliminator projection.
pub(super) fn unwrap_elim_projection<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    large_unwrap_to_domain: &HashMap<DefId, DomainId>,
    step_alias_to_zfn: &HashMap<DefId, ZfnId>,
    mut ty: Ty<'tcx>,
) -> Ty<'tcx> {
    for _ in 0..8 {
        match ty.kind() {
            TyKind::Alias(_, alias) => match alias.kind {
                ty::AliasTyKind::Projection { def_id }
                    if def_id == kernel.nf_assoc
                        || def_id == kernel.below_pair_fst_assoc
                        || large_unwrap_to_domain.contains_key(&def_id) =>
                {
                    ty = alias.self_ty();
                }
                ty::AliasTyKind::Free { def_id } if step_alias_to_zfn.contains_key(&def_id) => {
                    ty = tcx
                        .type_of(def_id)
                        .instantiate(tcx, alias.args)
                        .skip_normalization();
                }
                _ => break,
            },
            _ => break,
        }
    }
    ty
}

/// Peel `<Scrut as HasEval>::__NF` to recover the surface scrutinee `Ty<'tcx>`.
pub(super) fn unwrap_nf<'tcx>(kernel: &KernelDefs, ty: Ty<'tcx>) -> Ty<'tcx> {
    if let Some((assoc_did, inner)) = compat::as_projection(ty) {
        if assoc_did == kernel.nf_assoc {
            return inner;
        }
    }
    ty
}

/// Inspect a standalone `zfn`'s `eval_impl` `type __NF` (or its `__CanCall`
/// impl on `Dtt::Evaluator`) to detect if it delegates directly to a top-level
/// parameter `_match_0` module (across `Small`, `SmallBelow`, `Large`,
/// `LargeBelow`, and `PiMotive`).
#[allow(clippy::too_many_arguments)]
pub(super) fn detect_top_match<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    elim_assoc_to_domain: &HashMap<DefId, DomainId>,
    large_unwrap_to_domain: &HashMap<DefId, DomainId>,
    brec_matcher_to_zenum: &HashMap<DefId, ZenumId>,
    step_alias_to_zfn: &HashMap<DefId, ZfnId>,
    matcher_struct_to_match: &HashMap<DefId, MatchId>,
    can_computes_by_mod: &HashMap<DefId, Vec<DefId>>,
    zfn: &ZfnDef,
) -> Option<MatchId> {
    let ZfnBody::Direct {
        eval_impl: Some(eval_local),
        return_check_impl: None,
    } = zfn.body
    else {
        return None;
    };
    let mut candidate_tys = Vec::new();
    if let Some((_, out_ty, _)) =
        compat::impl_assoc_type_by_def(tcx, eval_local.to_def_id(), kernel.nf_assoc)
    {
        candidate_tys.push(out_ty);
    }
    if let Some(cc_traits) = can_computes_by_mod.get(&zfn.id.0) {
        if let Some(local_mod) = zfn.id.0.as_local() {
            for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                if !tcx.impl_is_of_trait(impl_local) {
                    continue;
                }
                let tr = compat::impl_trait_ref(tcx, impl_local.to_def_id());
                if cc_traits.contains(&tr.def_id) {
                    for item in tcx
                        .associated_items(impl_local.to_def_id())
                        .in_definition_order()
                    {
                        if matches!(item.kind, ty::AssocKind::Type { .. }) {
                            candidate_tys.push(compat::type_of(tcx, item.def_id));
                        }
                    }
                }
            }
        }
    }
    for out_ty in candidate_tys {
        let inner_ty = unwrap_elim_projection(
            tcx,
            kernel,
            large_unwrap_to_domain,
            step_alias_to_zfn,
            out_ty,
        );
        if let Some((mid, _)) = extract_elim_matcher(
            kernel,
            elim_assoc_to_domain,
            brec_matcher_to_zenum,
            matcher_struct_to_match,
            inner_ty,
        ) {
            if tcx.parent(mid.0) == zfn.id.0 {
                return Some(mid);
            }
        }
        if let TyKind::Alias(_, alias) = inner_ty.kind() {
            for arg_ty in alias.args.types() {
                let sub = unwrap_elim_projection(
                    tcx,
                    kernel,
                    large_unwrap_to_domain,
                    step_alias_to_zfn,
                    arg_ty,
                );
                if let Some((mid, _)) = extract_elim_matcher(
                    kernel,
                    elim_assoc_to_domain,
                    brec_matcher_to_zenum,
                    matcher_struct_to_match,
                    sub,
                ) {
                    if tcx.parent(mid.0) == zfn.id.0 {
                        return Some(mid);
                    }
                }
            }
        }
    }
    None
}

/// Extract `(MatchId, scrut_ty)` from an eliminator projection
/// `<Eval<Scrut> as Dom::Elim<...>>::Rec<Matcher<...>>` or
/// `<Eval<Scrut> as Dom::Elim<...>>::Rec<Dom::below::BRecMatcher<StepImpl<...>>>`
/// purely by `DefId` lookup.
pub(super) fn extract_elim_matcher<'tcx>(
    kernel: &KernelDefs,
    elim_assoc_to_domain: &HashMap<DefId, DomainId>,
    brec_matcher_to_zenum: &HashMap<DefId, ZenumId>,
    matcher_struct_to_match: &HashMap<DefId, MatchId>,
    ty: Ty<'tcx>,
) -> Option<(MatchId, Ty<'tcx>)> {
    let TyKind::Alias(_, alias) = ty.kind() else {
        return None;
    };
    let ty::AliasTyKind::Projection { def_id: elim_assoc } = alias.kind else {
        return None;
    };
    if !elim_assoc_to_domain.contains_key(&elim_assoc) {
        return None;
    }
    let mut matcher_ty = alias.args.types().last()?;
    if let TyKind::Adt(adt, args) = matcher_ty.kind() {
        if brec_matcher_to_zenum.contains_key(&adt.did()) {
            matcher_ty = args.types().next()?;
        }
    }
    let TyKind::Adt(matcher_adt, _) = matcher_ty.kind() else {
        return None;
    };
    let &mid = matcher_struct_to_match.get(&matcher_adt.did())?;
    Some((mid, unwrap_nf(kernel, alias.self_ty())))
}
