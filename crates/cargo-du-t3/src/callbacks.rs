//! `rustc_driver::Callbacks` implementation buffering diagnostics until Phase
//! 2 `Program` collection and checks run in `after_expansion`.

use std::sync::{Arc, Mutex};

use rustc_driver::{Callbacks, Compilation};
use rustc_interface::interface;
use rustc_middle::ty::TyCtxt;

use crate::abi::ABI;
use crate::checks;
use crate::compat;
use crate::diag::DiagSink;
use crate::output::{self, BufferState};
use crate::program::Program;

/// Driver callbacks enforcing proactive DTT checks before `analysis` runs and
/// replacing resolution-time privacy diagnostics with structured `[dtt]` errors.
pub struct DttCallbacks {
    /// Shared in-memory structured diagnostic sink.
    sink: DiagSink,
    /// When set, rendered rustc text is discarded (in-process library calls).
    silent: bool,
    /// Shared buffered-emitter state used to defer pre-analysis diagnostics.
    buffer: Arc<Mutex<BufferState>>,
}

impl DttCallbacks {
    /// Create callbacks with a fresh [`DiagSink`] and normal stderr rendering.
    pub fn new() -> Self {
        Self {
            sink: DiagSink::new(),
            silent: false,
            buffer: Arc::new(Mutex::new(BufferState::default())),
        }
    }

    /// Create callbacks that share `sink` and discard all rendered text.
    pub fn collecting(sink: DiagSink) -> Self {
        Self {
            sink,
            silent: true,
            buffer: Arc::new(Mutex::new(BufferState::default())),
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
        let state = self.buffer.clone();
        config.psess_created = Some(Box::new(move |psess| {
            let sm = psess.clone_source_map();
            let inner = if silent {
                compat::make_silent_snippet_emitter(sm.clone())
            } else {
                compat::make_snippet_emitter(color, sm.clone())
            };
            let emitter = output::install_emitter(&state, Box::new(inner), Some(sm));
            psess.dcx().set_emitter(Box::new(emitter));
        }));
    }

    fn after_expansion<'tcx>(
        &mut self,
        _compiler: &interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> Compilation {
        if tcx.dcx().has_errors().is_some() {
            if let Some(prog) = Program::collect(tcx) {
                let abi = ABI::from_program(tcx, &prog);
                let ir = abi.reconstruct_ir();
                let spans = checks::seal_privacy_spans(tcx, ir.program());
                if !spans.is_empty() {
                    let dropped = output::drop_diagnostics_in_spans(&self.buffer, &spans);
                    if dropped > 0 && tcx.dcx().err_count() == dropped {
                        tcx.dcx().reset_err_count();
                    }
                    output::with_incidental_suppressed(|| {
                        checks::check_seal_privacy(tcx, ir.program(), &self.sink)
                    });
                    output::flush_all(&self.buffer, tcx.dcx());
                    return if tcx.dcx().has_errors().is_some() {
                        Compilation::Stop
                    } else {
                        Compilation::Continue
                    };
                }
            }
            output::flush_all(&self.buffer, tcx.dcx());
            return Compilation::Continue;
        }

        let Some(prog) = Program::collect(tcx) else {
            output::flush_all(&self.buffer, tcx.dcx());
            return Compilation::Continue;
        };
        let abi = ABI::from_program(tcx, &prog);
        let ir = abi.reconstruct_ir();
        output::with_incidental_suppressed(|| ir.check_all(&self.sink));
        output::flush_all(&self.buffer, tcx.dcx());

        if tcx.dcx().has_errors().is_some() {
            Compilation::Stop
        } else {
            Compilation::Continue
        }
    }
}
