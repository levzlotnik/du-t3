//! Phase 2A (structural cross-checks + named typed holes) and Phase 2B
//! (targeted `InfCx` trait-solver checks + real `tcx`-level `IsDefEq` checks)
//! executed in `Callbacks::after_expansion` before rustc's `analysis` pass runs.

mod arm_bounds;
mod closed_world;
mod def_eq;
mod exhaustiveness;
mod holes;
pub(crate) use holes::views as hole_views;
mod solver;
mod solver_crawl;
mod struct_lits;
mod termination;
mod value_param_eq;

pub(crate) use exhaustiveness::{ctor_skeleton, ctor_skeleton_with_subst};
pub(crate) use solver::syntactic_infer_type;

use std::collections::BTreeMap;

use rustc_middle::ty::TyCtxt;

use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic, HoleInfoView};
use crate::program::{HoleId, Program};

/// Run all Phase 2A structural checks and named typed-hole checks, followed by
/// Phase 2B targeted solver and `IsDefEq` checks when Phase 2A reported no errors.
pub fn run_all<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let views = holes::views(tcx, prog);
    run_all_with_views(tcx, prog, sink, &views);
}

/// Run every check using precomputed hole views so service passes never render
/// each hole twice.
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

    exhaustiveness::check(tcx, prog, sink);
    arm_bounds::check(tcx, prog, sink);
    struct_lits::check(tcx, prog, sink);
    closed_world::check(tcx, prog, sink);
    termination::check(tcx, prog, sink);

    if tcx.dcx().has_errors().is_none() {
        solver::check(tcx, prog, sink);
    }
    if tcx.dcx().has_errors().is_none() {
        def_eq::check(tcx, prog, sink);
    }

    holes::check_with_views(tcx, prog, sink, hole_views);
    value_param_eq::check(tcx, prog, sink);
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

    exhaustiveness::check(tcx, prog, sink);
    arm_bounds::check(tcx, prog, sink);
    struct_lits::check(tcx, prog, sink);
    closed_world::check(tcx, prog, sink);
    termination::check(tcx, prog, sink);

    if tcx.dcx().has_errors().is_none() {
        solver::check(tcx, prog, sink);
    }
    if tcx.dcx().has_errors().is_none() {
        def_eq::check(tcx, prog, sink);
    }
    value_param_eq::check(tcx, prog, sink);
}
