//! Translate `<zfn>::holes::<name>::Hole<Caps...>` generics and predicates
//! into deep-embedded [`HoleBinding`] entries.
//!
//! Comparing `ty::RegionKind::ReEarlyParam` indices directly avoids lifetime
//! string mismatches (`'a` vs `a`), and filtering compiler-synthesized `IH_*`
//! induction-hypothesis parameters keeps `context` surface-accurate.

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};

use crate::compat;
use crate::program::{ExprKind, Program};

use super::{HoleBinding, lattice};

/// Extract ordered local [`HoleBinding`] entries from `hole_struct`'s generics
/// and explicit predicates.
pub(crate) fn extract_context<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_struct: DefId,
) -> Vec<HoleBinding<'tcx>> {
    let gens = tcx.generics_of(hole_struct);
    let preds: Vec<ty::Clause<'tcx>> = compat::explicit_predicates_of(tcx, hole_struct)
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    let env = compat::elaborated_param_env(tcx, preds.iter().copied());
    let mut entries = Vec::with_capacity(gens.own_params.len());

    for param in &gens.own_params {
        match param.kind {
            ty::GenericParamDefKind::Lifetime => {
                let mut outlives = Vec::new();
                for clause in &preds {
                    if let ty::ClauseKind::RegionOutlives(ro) = clause.kind().skip_binder() {
                        let matches_param = match ro.0.kind() {
                            ty::RegionKind::ReEarlyParam(ep) => ep.index == param.index,
                            _ => false,
                        };
                        if matches_param && !outlives.contains(&ro.1) {
                            outlives.push(ro.1);
                        }
                    }
                }
                entries.push(HoleBinding::Lifetime {
                    param_index: param.index,
                    name: param.name,
                    outlives,
                });
            }
            ty::GenericParamDefKind::Type { .. } => {
                let target_ty = Ty::new_param(tcx, param.index, param.name);
                if is_internal_ih_binding(tcx, prog, param.name.as_str(), target_ty, &preds) {
                    continue;
                }
                let bounds =
                    lattice::extract_direct_from_clauses(tcx, prog, env, target_ty, &preds);
                entries.push(HoleBinding::Type {
                    param_index: param.index,
                    name: param.name,
                    ty: target_ty,
                    bounds,
                });
            }
            ty::GenericParamDefKind::Const { .. } => {
                let ty = compat::type_of(tcx, param.def_id);
                entries.push(HoleBinding::Const {
                    param_index: param.index,
                    name: param.name,
                    ty,
                });
            }
        }
    }
    entries
}

/// Whether a captured type parameter is an internal match induction-hypothesis
/// carrier (`IH_*` bounded solely by `TypeCheck<MatchAsType>`).
fn is_internal_ih_binding<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    name: &str,
    target_ty: Ty<'tcx>,
    preds: &[ty::Clause<'tcx>],
) -> bool {
    if !name.starts_with("IH_") {
        return false;
    }
    let mut saw_internal = false;
    for clause in preds {
        if let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
            if tp.self_ty() != target_ty {
                continue;
            }
            if lattice::is_internal_supertrait(tcx, prog, tp.def_id()) {
                continue;
            }
            if tp.def_id() == prog.kernel.type_check {
                if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                    if let TyKind::Adt(adt, _) = arg_ty.kind() {
                        if matches!(
                            prog.exprs.get(&adt.did()).map(|e| &e.kind),
                            Some(ExprKind::InternalType(_))
                        ) {
                            saw_internal = true;
                            continue;
                        }
                    }
                }
            }
            return false;
        }
    }
    saw_internal
}
