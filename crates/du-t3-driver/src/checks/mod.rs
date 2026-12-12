//! Phase 2A (structural cross-checks + named typed holes) and Phase 2B
//! (targeted `InfCx` trait-solver checks + real `tcx`-level `IsDefEq` checks)
//! executed in `Callbacks::after_expansion` before rustc's `analysis` pass runs.

mod arm_bounds;
mod closed_world;
mod def_eq;
mod exhaustiveness;
mod holes;
mod solver;
mod struct_lits;
mod termination;

pub(crate) use exhaustiveness::ctor_skeleton;

use rustc_middle::ty::TyCtxt;

use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::program::Program;

/// Run all Phase 2A structural checks and named typed-hole checks, followed by
/// Phase 2B targeted solver and `IsDefEq` checks when Phase 2A reported no errors.
pub fn run_all<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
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
    holes::check(tcx, prog, sink);

    if tcx.dcx().has_errors().is_none() {
        solver::check(tcx, prog, sink);
    }
    if tcx.dcx().has_errors().is_none() {
        def_eq::check(tcx, prog, sink);
    }
}
