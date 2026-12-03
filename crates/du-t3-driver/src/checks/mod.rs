//! Phase 2A (structural cross-checks) and Phase 2B (targeted `InfCx`
//! trait-solver checks) executed in `Callbacks::after_expansion` before
//! rustc's `analysis` pass runs.

mod arm_bounds;
mod closed_world;
mod exhaustiveness;
mod solver;
mod struct_lits;
mod termination;

use rustc_middle::ty::TyCtxt;

use crate::program::Program;

/// Run all Phase 2A structural checks, followed by Phase 2B targeted solver
/// checks when Phase 2A reported no structural errors.
pub fn run_all<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) {
    exhaustiveness::check(tcx, prog);
    arm_bounds::check(tcx, prog);
    struct_lits::check(tcx, prog);
    closed_world::check(tcx, prog);
    termination::check(tcx, prog);

    if tcx.dcx().has_errors().is_none() {
        solver::check(tcx, prog);
    }
}
