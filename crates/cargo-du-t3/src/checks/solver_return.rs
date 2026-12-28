//! Phase 2B return-index checking for `zfn` arm and direct-body results.
//!
//! Checks domain index ATB equalities on a return-result associated type and
//! renders found/expected indices in surface syntax without leaking lowered
//! helper projections.

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, GenericArgsRef, Ty, TyCtxt, TyKind};
use rustc_span::Span;

use crate::compat::{self, CheckVerdict};
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::Program;

use super::solver::format_expr_term;

/// Check a return-result associated type's domain index ATB equalities
/// (`<Result as Intro>::Idx = expected`) and report a clean return mismatch
/// when one is definitely unsatisfiable.
#[allow(clippy::too_many_arguments)]
pub(super) fn check_arm_return_index<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ty::ParamEnv<'tcx>,
    out_assoc: DefId,
    trait_args: GenericArgsRef<'tcx>,
    fn_name: &str,
    out_ty: Ty<'tcx>,
    out_span: Span,
    sink: &DiagSink,
) -> bool {
    for clause in compat::item_bounds(tcx, out_assoc, trait_args) {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        if !matches!(tp.polarity, ty::PredicatePolarity::Positive)
            || tp.def_id() != prog.kernel.is_def_eq
        {
            continue;
        }
        let lhs = tp.self_ty();
        let Some((idx_assoc, _)) = compat::as_projection(lhs) else {
            continue;
        };
        if !prog.intro_to_domain.contains_key(&tcx.parent(idx_assoc)) {
            continue;
        }
        let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
            continue;
        };
        if !matches!(
            compat::check_predicate(tcx, env, clause.as_predicate()),
            CheckVerdict::Unsatisfied
        ) {
            continue;
        }
        let found_ty = normalize_index_ty(tcx, prog, env, lhs);
        let expected_ty = normalize_index_ty(tcx, prog, env, rhs);
        if ty_has_generated_projection(tcx, prog, found_ty)
            || ty_has_generated_projection(tcx, prog, expected_ty)
        {
            continue;
        }
        let found = pretty::pretty_ty_structural(tcx, prog, found_ty);
        let expected_rhs = pretty::pretty_ty_structural(tcx, prog, expected_ty);
        let idx_name = tcx.item_name(idx_assoc);
        let expected = format!("{idx_name} = {expected_rhs}");
        let found_label = format!("{idx_name} = {found}");
        let rhs_str = format_expr_term(tcx, prog, out_ty);
        let message = format!(
            "[dtt] return expression `{rhs_str}` in `{fn_name}` has index `{found_label}`, expected `{expected}`"
        );
        tcx.dcx().struct_span_err(out_span, message.clone()).emit();
        sink.push(
            DttDiagnostic::error(DiagKind::ReturnTypeMismatch, message)
                .with_span(diag::span_info(tcx.sess.source_map(), out_span))
                .with_expected(expected)
                .with_found(found_label),
        );
        return true;
    }
    false
}

/// Whether `ty` contains a projection on a macro-generated helper trait
/// (other than a surface domain `Intro` index projection).
fn ty_has_generated_projection<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, ty: Ty<'tcx>) -> bool {
    if let Some((did, inner)) = compat::as_projection(ty) {
        let trait_id = tcx.parent(did);
        if !prog.intro_to_domain.contains_key(&trait_id)
            && (prog.arm_check_to_match.contains_key(&trait_id)
                || prog.return_check_to_zfn.contains_key(&trait_id)
                || prog.return_check_to_sig.contains_key(&trait_id)
                || prog.match_input_to_match.contains_key(&trait_id)
                || prog.compute_block_to_block.contains_key(&trait_id)
                || prog.capture_to_block.contains_key(&trait_id))
        {
            return true;
        }
        if ty_has_generated_projection(tcx, prog, inner) {
            return true;
        }
    }
    match ty.kind() {
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => args
            .types()
            .any(|arg| ty_has_generated_projection(tcx, prog, arg)),
        TyKind::Tuple(elems) => elems
            .iter()
            .any(|elem| ty_has_generated_projection(tcx, prog, elem)),
        TyKind::Slice(elem) | TyKind::Array(elem, _) => {
            ty_has_generated_projection(tcx, prog, *elem)
        }
        TyKind::Ref(_, elem, _) | TyKind::RawPtr(elem, _) => {
            ty_has_generated_projection(tcx, prog, *elem)
        }
        _ => false,
    }
}

/// Normalize a domain index type via `HasEval::__NF` or projection
/// normalization for return-index diagnostics.
fn normalize_index_ty<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Ty<'tcx> {
    compat::eval_normalize(tcx, prog.kernel.nf_assoc, env, ty)
        .or_else(|| compat::normalize_ty(tcx, env, ty))
        .unwrap_or(ty)
}
