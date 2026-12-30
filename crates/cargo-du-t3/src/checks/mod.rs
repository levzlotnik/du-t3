//! Phase 2A (structural cross-checks + named typed holes) and Phase 2B
//! (targeted `InfCx` trait-solver checks + real `tcx`-level `IsDefEq` checks)
//! executed in `Callbacks::after_expansion` before rustc's `analysis` pass runs.

mod arm_bounds;
mod closed_world;
mod def_eq;
mod exhaustiveness;
mod holes;
pub(crate) use holes::views as hole_views;
mod sites;
mod solver;
mod solver_crawl;
mod solver_return;
mod struct_lits;
mod termination;
mod value_param_eq;

pub(crate) use closed_world::{check_seal_privacy, seal_privacy_spans};
pub(crate) use sites::is_generated_def;
pub(crate) use exhaustiveness::{ctor_skeleton, ctor_skeleton_with_subst};
pub(crate) use solver::syntactic_infer_type;

use std::collections::BTreeMap;

use rustc_middle::ty::TyCtxt;

use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic, HoleInfoView, Severity};
use crate::program::{HoleId, Program};

/// Run all Phase 2A structural checks and named typed-hole checks, followed by
/// Phase 2B targeted solver and `IsDefEq` checks when Phase 2A reported no errors.
pub fn run_all<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let views = holes::views(tcx, prog);
    run_all_with_views(tcx, prog, sink, &views);
}

/// Run ABI-layer checks (`abi_errors` and closed-world `InferType` / `Gate` /
/// `Sealed` invariants).
pub fn check_abi_layer<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for err in &prog.abi_errors {
        tcx.dcx().struct_span_err(err.span, err.message.clone()).emit();
        sink.push(
            DttDiagnostic::error(DiagKind::MalformedDomain, err.message.clone())
                .with_span(diag::span_info(tcx.sess.source_map(), err.span)),
        );
    }
    closed_world::check(tcx, prog, sink);
}

/// Run semantic IR checks (exhaustiveness, arm bounds, struct literals,
/// termination/SCT, external sites, solver checks, `IsDefEq`, typed holes, and
/// `ValueParamDefEq`).
pub fn check_ir_layer<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let views = holes::views(tcx, prog);
    let initial_err_count = tcx.dcx().err_count();
    exhaustiveness::check(tcx, prog, sink);
    arm_bounds::check(tcx, prog, sink);
    struct_lits::check(tcx, prog, sink);
    termination::check(tcx, prog, sink);
    if !has_phase_errors(tcx, sink, initial_err_count) {
        sites::check(tcx, prog, sink);
    }
    if !has_phase_errors(tcx, sink, initial_err_count) {
        solver::check(tcx, prog, sink);
    }
    if !has_phase_errors(tcx, sink, initial_err_count) {
        def_eq::check(tcx, prog, sink);
    }
    holes::check_with_views(tcx, prog, sink, &views);
    value_param_eq::check(tcx, prog, sink);
    finalize_phase_errors(tcx, sink, initial_err_count);
}

/// Run all ABI and semantic IR checks using precomputed hole views so service
/// passes never render each hole twice.
pub fn run_all_with_views<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    sink: &DiagSink,
    hole_views: &BTreeMap<HoleId, HoleInfoView>,
) {
    for err in &prog.abi_errors {
        tcx.dcx().struct_span_err(err.span, err.message.clone()).emit();
        sink.push(
            DttDiagnostic::error(DiagKind::MalformedDomain, err.message.clone())
                .with_span(diag::span_info(tcx.sess.source_map(), err.span)),
        );
    }

    let initial_err_count = tcx.dcx().err_count();
    exhaustiveness::check(tcx, prog, sink);
    arm_bounds::check(tcx, prog, sink);
    struct_lits::check(tcx, prog, sink);
    closed_world::check(tcx, prog, sink);
    termination::check(tcx, prog, sink);
    if !has_phase_errors(tcx, sink, initial_err_count) {
        sites::check(tcx, prog, sink);
    }
    if !has_phase_errors(tcx, sink, initial_err_count) {
        solver::check(tcx, prog, sink);
    }
    if !has_phase_errors(tcx, sink, initial_err_count) {
        def_eq::check(tcx, prog, sink);
    }

    holes::check_with_views(tcx, prog, sink, hole_views);
    value_param_eq::check(tcx, prog, sink);
    finalize_phase_errors(tcx, sink, initial_err_count);
}

/// Whether Phase 2 has recorded any structured error, discarding incidental
/// rustc diagnostics raised by internal probes when the sink is clean.
fn has_phase_errors<'tcx>(
    tcx: TyCtxt<'tcx>,
    sink: &DiagSink,
    initial_err_count: usize,
) -> bool {
    if sink
        .snapshot()
        .iter()
        .any(|diag| diag.severity == Severity::Error)
    {
        return true;
    }
    if initial_err_count == 0 && tcx.dcx().has_errors().is_some() {
        tcx.dcx().reset_err_count();
    }
    false
}

/// Clear incidental rustc error state once all Phase 2 checks finish.
fn finalize_phase_errors<'tcx>(
    tcx: TyCtxt<'tcx>,
    sink: &DiagSink,
    initial_err_count: usize,
) {
    if initial_err_count == 0
        && !sink
            .snapshot()
            .iter()
            .any(|diag| diag.severity == Severity::Error)
        && tcx.dcx().has_errors().is_some()
    {
        tcx.dcx().reset_err_count();
    }
}

/// Run all non-hole checks for speculative hole-fill validation. Named typed
/// holes stay silent so Phase 2B solver checks still run on filled bodies;
/// targets that still contain remaining holes are skipped by the solver.
pub fn run_all_for_fill<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for err in &prog.abi_errors {
        tcx.dcx().struct_span_err(err.span, err.message.clone()).emit();
        sink.push(
            DttDiagnostic::error(DiagKind::MalformedDomain, err.message.clone())
                .with_span(diag::span_info(tcx.sess.source_map(), err.span)),
        );
    }

    let initial_err_count = tcx.dcx().err_count();
    exhaustiveness::check(tcx, prog, sink);
    arm_bounds::check(tcx, prog, sink);
    struct_lits::check(tcx, prog, sink);
    closed_world::check(tcx, prog, sink);
    termination::check(tcx, prog, sink);
    if !has_phase_errors(tcx, sink, initial_err_count) {
        sites::check(tcx, prog, sink);
    }
    if !has_phase_errors(tcx, sink, initial_err_count) {
        solver::check(tcx, prog, sink);
    }
    if !has_phase_errors(tcx, sink, initial_err_count) {
        def_eq::check(tcx, prog, sink);
    }
    value_param_eq::check(tcx, prog, sink);
    finalize_phase_errors(tcx, sink, initial_err_count);
}
