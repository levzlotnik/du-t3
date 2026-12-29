//! Phase 2A, Check 4 — Closed-world domain invariants:
//! 1. **Closed `InferType`**: rejects any `impl InferType` (local or upstream)
//!    targeting a DTT domain's `AsType<...>` whose `Self` is not a canonical
//!    introduction inside `{Dom}::intro` (`Ctor`, `Data`, or `Lambda`) or a
//!    compiler-emitted expression carrier (`ZfnApp`, `PiApp`,
//!    `Block`, `Match`, `PiMotiveStep`, `PiMotiveLam`, `MatchArm`, or field
//!    projection).
//! 2. **Sealed `Gate` / `Sealed`**: rejects any local impl of a DTT domain's
//!    `formation::Gate` or `formation::seal::Sealed` on a non-canonical type
//!    (preempting rustc's `E0277`).

use rustc_middle::ty::{TyCtxt, TyKind};
use rustc_span::Span;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::program::{ExprKind, GateImpl, Program};

/// A sealed-domain impl found outside the owning domain module.
struct SealViolation {
    /// Span of the offending impl item.
    span: Span,
    /// Domain module path.
    dom_name: String,
    /// Implemented `Self` type rendered in surface syntax.
    self_str: String,
}

/// Collect sealed-trait impls declared outside their owning DTT domain,
/// detected structurally through `Program::gate_to_domain` and each domain's
/// `sealed` trait `DefId`.
fn seal_violations<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    imp: &GateImpl<'tcx>,
) -> Option<SealViolation> {
    let dom = prog.domain(imp.dom_id)?;
    let trait_ref = compat::impl_trait_ref(tcx, imp.impl_def_id.to_def_id());
    if dom.sealed() != Some(trait_ref.def_id) {
        return None;
    }
    if is_within_module(tcx, imp.impl_def_id.to_def_id(), dom.mod_id()) {
        return None;
    }
    Some(SealViolation {
        span: imp.span,
        dom_name: compat::clean_def_path(tcx, imp.dom_id.def_id()),
        self_str: compat::format_dtt_ty(tcx, prog, imp.self_ty),
    })
}

/// Whether `def_id` is declared inside `module` or any descendant module of it.
fn is_within_module(tcx: TyCtxt<'_>, def_id: rustc_hir::def_id::DefId, module: rustc_hir::def_id::DefId) -> bool {
    let mut cur = tcx.parent(def_id);
    loop {
        if cur == module {
            return true;
        }
        if !cur.is_local() || tcx.def_kind(cur) != rustc_hir::def::DefKind::Mod {
            return false;
        }
        let Some(parent) = tcx.opt_parent(cur) else {
            return false;
        };
        cur = parent;
    }
}

/// Return the item spans of every local sealed-trait privacy violation.
pub fn seal_privacy_spans<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<Span> {
    prog.local_gate_impls
        .iter()
        .filter_map(|imp| seal_violations(tcx, prog, imp).map(|v| v.span))
        .collect()
}

/// Emit structured [`DiagKind::SealPrivacy`] diagnostics for every local
/// sealed-trait impl written outside its domain module.
fn emit_seal_violation<'tcx>(
    tcx: TyCtxt<'tcx>,
    violation: SealViolation,
    sink: &DiagSink,
) {
    let message = format!(
        "[dtt] domain seal privacy: cannot name or implement the sealed trait of `{}` for `{}`; `formation::seal` is private to prevent rogue inhabitants",
        violation.dom_name, violation.self_str
    );
    let help = format!(
        "`{}` is closed: its inhabitants are fixed to its canonical declarations",
        violation.dom_name
    );
    let mut err = tcx.dcx().struct_span_err(violation.span, message.clone());
    err.help(help.clone());
    err.emit();
    sink.push(
        DttDiagnostic::error(DiagKind::SealPrivacy, message)
            .with_span(diag::span_info(tcx.sess.source_map(), violation.span))
            .with_expected(violation.dom_name)
            .with_found(violation.self_str)
            .with_help(help),
    );
}

/// Check only sealed-trait privacy violations for crates that already carry
/// resolution-time errors (preempting a raw private-module diagnostic).
pub fn check_seal_privacy<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    sink: &DiagSink,
) {
    for imp in &prog.local_gate_impls {
        if let Some(violation) = seal_violations(tcx, prog, imp) {
            emit_seal_violation(tcx, violation, sink);
        }
    }
}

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
        if let Some(violation) = seal_violations(tcx, prog, imp) {
            emit_seal_violation(tcx, violation, sink);
            continue;
        }
        let Some(dom) = prog.domain(imp.dom_id) else {
            continue;
        };
        if is_within_module(tcx, imp.impl_def_id.to_def_id(), dom.mod_id()) {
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
