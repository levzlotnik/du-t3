//! Phase 2A, Check 4 — Closed-world domain invariants:
//! 1. **Closed `InferType`**: rejects any `impl InferType` (local or upstream)
//!    targeting a DTT domain's `AsType<...>` whose `Self` is not a canonical
//!    introduction inside `{Dom}::intro` (`Ctor`, `Data`, or `Lambda`) or a
//!    compiler-emitted expression carrier (`ZfnApp`, `PiApp`, `PiAdapter`,
//!    `Block`, `Match`, `PiMotiveStep`, `PiMotiveLam`, `MatchArm`, or field
//!    projection).
//! 2. **Sealed `Gate` / `Sealed`**: rejects any local impl of a DTT domain's
//!    `formation::Gate` or `formation::seal::Sealed` on a non-canonical type
//!    (preempting rustc's `E0277`).

use rustc_middle::ty::{TyCtxt, TyKind};

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::program::{ExprKind, Program};

/// Verify closed `InferType` and sealed `Gate` invariants across `Program`.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for imp in &prog.infer_type_impls {
        let Some(target_ty) = imp.target_ty else {
            continue;
        };
        let TyKind::Adt(target_adt, _) = target_ty.kind() else {
            continue;
        };
        let Some(&dom_id) = prog.as_type_to_domain.get(&target_adt.did()) else {
            continue;
        };
        let Some(dom) = prog.domain(dom_id) else {
            continue;
        };
        let canonical = dom.canonical_intros();
        let is_allowed_infer = match imp.self_ty.kind() {
            TyKind::Adt(self_adt, _) => {
                let did = self_adt.did();
                canonical.contains(&did)
                    || prog.app_struct_to_zfn.contains_key(&did)
                    || prog.field_proj_to_zstruct.contains_key(&did)
                    || matches!(
                        prog.exprs.get(&did).map(|e| &e.kind),
                        Some(
                            ExprKind::PiApp(_)
                                | ExprKind::PiAdapter(_)
                                | ExprKind::Block(_)
                                | ExprKind::Match(_)
                                | ExprKind::MatchArm(_)
                                | ExprKind::PiMotiveStep(_)
                                | ExprKind::PiMotiveLam(_)
                        )
                    )
            }
            _ => false,
        };
        if !is_allowed_infer {
            let dom_name = compat::clean_def_path(tcx, dom_id.def_id());
            let self_str = compat::format_dtt_ty(tcx, prog, imp.self_ty);
            let message = format!(
                "[dtt] rogue `InferType` impl for `{self_str}` targeting sealed DTT domain `{dom_name}`"
            );
            let note = format!(
                "only canonical introductions inside `{dom_name}::intro` may inhabit `{dom_name}::AsType`"
            );
            let mut err = tcx.dcx().struct_span_err(imp.span, message.clone());
            err.note(note.clone());
            err.emit();
            sink.push(
                DttDiagnostic::error(DiagKind::ClosedWorldViolation, message)
                    .with_span(diag::span_info(tcx.sess.source_map(), imp.span))
                    .with_expected(dom_name)
                    .with_found(self_str)
                    .with_help(note),
            );
        }
    }

    for imp in &prog.local_gate_impls {
        let Some(dom) = prog.domain(imp.dom_id) else {
            continue;
        };
        if tcx.parent(imp.impl_def_id.to_def_id()) == tcx.parent(dom.as_type()) {
            continue;
        }
        let canonical = dom.canonical_intros();
        let is_canonical = match imp.self_ty.kind() {
            TyKind::Adt(self_adt, _) => canonical.contains(&self_adt.did()),
            _ => false,
        };
        if !is_canonical {
            let dom_name = compat::clean_def_path(tcx, imp.dom_id.def_id());
            let self_str = compat::format_dtt_ty(tcx, prog, imp.self_ty);
            let message = format!(
                "[dtt] cannot implement sealed DTT domain `{dom_name}` externally for `{self_str}`"
            );
            let note = format!(
                "`{dom_name}` is closed: its inhabitants are fixed to its canonical declarations"
            );
            let mut err = tcx.dcx().struct_span_err(imp.span, message.clone());
            err.note(note.clone());
            err.emit();
            sink.push(
                DttDiagnostic::error(DiagKind::ClosedWorldViolation, message)
                    .with_span(diag::span_info(tcx.sess.source_map(), imp.span))
                    .with_expected(dom_name)
                    .with_found(self_str)
                    .with_help(note),
            );
        }
    }
}
