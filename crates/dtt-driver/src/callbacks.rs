//! `rustc_driver::Callbacks` implementation hooking `config` (`DttEmitter`)
//! and `after_expansion` (Phase 1 `Program` collection + Phase 2A/2B checks).

use rustc_driver::{Callbacks, Compilation};
use rustc_interface::interface;
use rustc_middle::ty::TyCtxt;

use crate::checks;
use crate::compat;
use crate::emitter::DttEmitter;
use crate::program::Program;

/// Driver callbacks enforcing proactive DTT checks before `analysis` runs and
/// enriching remaining Phase 3 diagnostics when `analysis` runs.
pub struct DttCallbacks;

impl Callbacks for DttCallbacks {
    fn config(&mut self, config: &mut interface::Config) {
        let color = config.opts.color;
        config.psess_created = Some(Box::new(move |psess| {
            let sm = psess.clone_source_map();
            let inner = compat::make_snippet_emitter(color, sm);
            psess.dcx().set_emitter(Box::new(DttEmitter::new(inner)));
        }));
    }

    fn after_expansion<'tcx>(
        &mut self,
        _compiler: &interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> Compilation {
        if tcx.dcx().has_errors().is_some() {
            return Compilation::Continue;
        }

        let Some(prog) = Program::collect(tcx) else {
            return Compilation::Continue;
        };

        checks::run_all(tcx, &prog);

        if tcx.dcx().has_errors().is_some() {
            Compilation::Stop
        } else {
            Compilation::Continue
        }
    }
}
