//! `rustc_driver::Callbacks` implementation hooking `config` (`DttEmitter`)
//! and `after_expansion` (Phase 1 `Program` collection + Phase 2A/2B checks).

use rustc_driver::{Callbacks, Compilation};
use rustc_interface::interface;
use rustc_middle::ty::TyCtxt;

use crate::checks;
use crate::compat;
use crate::diag::DiagSink;
use crate::emitter::DttEmitter;
use crate::program::Program;

/// Driver callbacks enforcing proactive DTT checks before `analysis` runs and
/// enriching remaining Phase 3 diagnostics when `analysis` runs.
pub struct DttCallbacks {
    /// Shared in-memory structured diagnostic sink.
    sink: DiagSink,
    /// When set, rendered rustc text is discarded (in-process library calls).
    silent: bool,
}

impl DttCallbacks {
    /// Create callbacks with a fresh [`DiagSink`] and normal stderr rendering.
    pub fn new() -> Self {
        Self {
            sink: DiagSink::new(),
            silent: false,
        }
    }

    /// Create callbacks that share `sink` and discard all rendered text.
    ///
    /// Used by [`crate::run_collecting`] so library calls never spam the
    /// caller's stdout/stderr while still collecting structured diagnostics.
    pub fn collecting(sink: DiagSink) -> Self {
        Self {
            sink,
            silent: true,
        }
    }
}

impl Default for DttCallbacks {
    fn default() -> Self {
        Self::new()
    }
}

impl Callbacks for DttCallbacks {
    fn config(&mut self, config: &mut interface::Config) {
        let color = config.opts.color;
        let silent = self.silent;
        let sink = self.sink.clone();
        config.psess_created = Some(Box::new(move |psess| {
            let sm = psess.clone_source_map();
            let inner = if silent {
                compat::make_silent_snippet_emitter(sm)
            } else {
                compat::make_snippet_emitter(color, sm)
            };
            psess
                .dcx()
                .set_emitter(Box::new(DttEmitter::new(inner, sink.clone())));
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

        crate::emitter::with_incidental_suppressed(|| checks::run_all(tcx, &prog, &self.sink));

        if tcx.dcx().has_errors().is_some() {
            Compilation::Stop
        } else {
            Compilation::Continue
        }
    }
}
