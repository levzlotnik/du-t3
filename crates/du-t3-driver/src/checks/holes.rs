//! Phase 2A — Named typed hole (`?name`) diagnostic reporter.
//!
//! All deep-embedded `'tcx` hole analysis lives in [`crate::holes`] and is
//! stored directly on [`Program::holes`]. This check projects each local
//! [`crate::holes::HoleInfo`] into its surface [`crate::diag::HoleInfoView`]
//! and emits a structured [`DiagKind::TypedHole`] error at `?name`'s span.

use std::collections::BTreeMap;

use rustc_middle::ty::TyCtxt;

use crate::diag::{DiagKind, DiagSink, DttDiagnostic, HoleInfoView};
use crate::program::{HoleId, Program};

/// Compute surface views for every local named typed hole exactly once.
pub(crate) fn views<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> BTreeMap<HoleId, HoleInfoView> {
    prog.local_holes
        .iter()
        .filter_map(|&hid| {
            let hole = prog.holes.get(&hid)?;
            Some((hid, hole.to_view(tcx, prog)))
        })
        .collect()
}

/// Emit `DiagKind::TypedHole` diagnostics using precomputed hole views.
pub(crate) fn check_with_views<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    sink: &DiagSink,
    views: &BTreeMap<HoleId, HoleInfoView>,
) {
    for &hid in &prog.local_holes {
        let Some(hole) = prog.holes.get(&hid) else {
            continue;
        };
        let Some(view) = views.get(&hid) else {
            continue;
        };
        let direct_display = if view.goal.direct.is_empty() {
            "<inferred>".to_string()
        } else {
            view.goal.direct.join(" + ")
        };
        let message = format!(
            "[dtt] typed hole `?{}` in `{}` expects `{direct_display}`",
            view.name, view.owner
        );

        let mut notes = Vec::new();
        for ind in &view.goal.indirect {
            notes.push(format!("additional obligation: `{ind}`"));
        }
        for entry in &view.context {
            if entry.bounds.is_empty() {
                notes.push(format!("in scope: `{}`", entry.name));
            } else {
                notes.push(format!(
                    "in scope: `{}: {}`",
                    entry.name,
                    entry.bounds.join(" + ")
                ));
            }
        }
        if !view.suggestions.in_scope.is_empty() {
            notes.push(format!(
                "matching in scope: {}",
                view.suggestions.in_scope.join(", ")
            ));
        }
        let help = format!(
            "replace `?{}` with a DTT term satisfying `{direct_display}`",
            view.name
        );

        let mut err = tcx.dcx().struct_span_err(hole.span, message.clone());
        for note in &notes {
            err.note(note.clone());
        }
        err.help(help.clone());
        err.emit();

        let mut diag_item = DttDiagnostic::error(DiagKind::TypedHole, message)
            .with_span(view.span.clone())
            .with_help(help)
            .with_notes(notes);
        if !view.goal.direct.is_empty() {
            diag_item = diag_item.with_expected(direct_display);
        }
        sink.push(diag_item);
    }
}
