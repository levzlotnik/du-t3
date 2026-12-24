//! Phase 2A — reject direct `IsDefEq` bounds on `Value`-typed parameters.
//!
//! A `Dom::Value` parameter already carries the canonical normal-form equality
//! `__NF = Self`. Adding `D: IsDefEq<Rhs>` directly on `D` requires a second,
//! potentially different normal-form equality, which rustc rejects with `E0284`
//! on the `Value` bound.
//!
//! Userspace fixes:
//! - Inside `du_t3::program!`, write `D := Rhs` (automatically flipped when
//!   `Rhs` is concrete or an expression) or gate with a boolean `zfn` such as
//!   `TNat::EqNat<D, Rhs> := TBool::True`.
//! - Outside `du_t3::program!`, flip to `Rhs: IsDefEq<D>` when `Rhs` is not
//!   itself a `Value`-typed parameter, gate with a boolean `zfn` application
//!   (`TNat::EqNat<D, Rhs>: IsDefEq<TBool::True>`), or specialize the `impl`
//!   head directly (`impl Foo<TNat::Zero>`).

use std::collections::HashSet;

use rustc_hir::def::DefKind;
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};
use rustc_span::Span;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::Program;

/// Check every local body owner for `D: IsDefEq<Rhs>` where `D` is also bounded
/// by a discovered domain `Value` judgement.
///
/// Trait default bodies are skipped: their `clauses_of` includes the trait's
/// own generic defaults, which is not a shape this lint needs to inspect and
/// can trip rustc's query machinery when instantiated from `after_expansion`.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let mut emitted_spans: HashSet<Span> = HashSet::new();
    for body_owner in tcx.hir_body_owners() {
        let def_id = body_owner.to_def_id();
        if tcx.def_kind(def_id) == DefKind::AssocFn
            && tcx.def_kind(tcx.parent(def_id)) == DefKind::Trait
        {
            continue;
        }
        check_owner(tcx, prog, def_id, &mut emitted_spans, sink);
    }
}

/// Inspect one function or method's own predicates plus, for inherent/trait
/// impl methods, the enclosing impl's predicates. Using `explicit_predicates_of`
/// avoids instantiating unrelated generic defaults on arbitrary body owners.
fn check_owner<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    def_id: rustc_hir::def_id::DefId,
    emitted_spans: &mut HashSet<Span>,
    sink: &DiagSink,
) {
    let mut preds = compat::explicit_predicates_of(tcx, def_id);
    if tcx.def_kind(def_id) == DefKind::AssocFn {
        let parent = tcx.parent(def_id);
        if matches!(tcx.def_kind(parent), DefKind::Impl { .. }) {
            preds.extend(compat::explicit_predicates_of(tcx, parent));
        }
    }
    let value_params: Vec<Ty<'tcx>> = preds
        .iter()
        .filter_map(|(clause, _)| {
            let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                return None;
            };
            if !prog.canonical_to_domain.contains_key(&tp.def_id()) {
                return None;
            }
            let self_ty = tp.self_ty();
            matches!(self_ty.kind(), TyKind::Param(_)).then_some(self_ty)
        })
        .collect();
    if value_params.is_empty() {
        return;
    }

    for (clause, span) in &preds {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        if tp.def_id() != prog.kernel.is_def_eq {
            continue;
        }
        let self_ty = tp.self_ty();
        if !matches!(self_ty.kind(), TyKind::Param(_)) {
            continue;
        }
        if !value_params.iter().any(|&value_ty| value_ty == self_ty) {
            continue;
        }
        let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
            continue;
        };
        if rhs == self_ty || rhs.walk().any(|arg| arg.as_type() == Some(self_ty)) {
            continue;
        }
        if !emitted_spans.insert(*span) {
            continue;
        }
        let lhs_text = pretty::pretty_ty(tcx, prog, self_ty);
        let rhs_text = pretty::pretty_ty(tcx, prog, rhs);
        let message = format!(
            "[dtt] direct `{lhs_text}: IsDefEq<{rhs_text}>` on a `Value`-typed parameter is \
             rejected: the parameter's canonical value equality conflicts with the `IsDefEq` \
             normal-form equality (rustc reports E0284 on the `Value` bound). Place the `fn`/`impl` \
             inside `du_t3::program!` and write `{lhs_text} := {rhs_text}` (or flip to \
             `{rhs_text}: IsDefEq<{lhs_text}>` when `{rhs_text}` is concrete/an expression), \
             gate with a boolean zfn application such as `TNat::EqNat<{lhs_text}, {rhs_text}> := \
             TBool::True` (outside `program!`: `: IsDefEq<TBool::True>`), specialize the `impl` \
             head, or use `check_eq` for a one-off equality query."
        );
        tcx.dcx().struct_span_err(*span, message.clone()).emit();
        sink.push(
            DttDiagnostic::error(DiagKind::ValueParamDefEq, message)
                .with_span(diag::span_info(tcx.sess.source_map(), *span)),
        );
    }
}
