//! Buffered diagnostic output used by the driver callbacks and query service.
//!
//! The buffered emitter defers diagnostics emitted before `after_expansion`,
//! letting Phase 2 privacy checks classify and replace resolution-time errors
//! such as `E0603` by span containment (never by message or code matching).
//! It also suppresses incidental non-`[dtt]` diagnostics raised while Phase 2
//! probes malformed definitions.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rustc_errors::emitter::{DynEmitter, Emitter};
use rustc_errors::{DiagCtxtHandle, DiagInner, Level};
use rustc_span::source_map::SourceMap;
use rustc_span::Span;

/// Suppresses incidental non-`[dtt]` diagnostics raised internally by rustc
/// while Phase 2 checks probe malformed definitions.
static SUPPRESS_INCIDENTAL: AtomicBool = AtomicBool::new(false);

/// Run `f` with incidental non-`[dtt]` rustc diagnostics suppressed.
pub fn with_incidental_suppressed<R>(f: impl FnOnce() -> R) -> R {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            SUPPRESS_INCIDENTAL.store(self.0, Ordering::Relaxed);
        }
    }
    let prev = SUPPRESS_INCIDENTAL.swap(true, Ordering::Relaxed);
    let _guard = Guard(prev);
    f()
}

/// Shared buffering state between the installed emitter and callbacks.
#[derive(Default)]
pub struct BufferState {
    /// Diagnostics emitted while buffering is active.
    pending: Vec<DiagInner>,
    /// Whether diagnostics should be forwarded immediately to the inner emitter.
    passthrough: bool,
    /// Whether the next emission should flush pending diagnostics and drop the
    /// triggering sentinel.
    flush_requested: bool,
}

/// Whether `diag` carries the driver's `[dtt]` diagnostic prefix.
fn is_dtt_diagnostic(diag: &DiagInner) -> bool {
    diag.messages
        .iter()
        .any(|(message, _)| message.as_str().is_some_and(|text| text.contains("[dtt]")))
}

/// Whether `diag` is an error-level diagnostic.
fn is_error_diagnostic(diag: &DiagInner) -> bool {
    matches!(diag.level(), Level::Error | Level::Fatal | Level::Bug)
}

/// Rustc emitter wrapper holding buffered diagnostics and the wrapped inner
/// emitter, shared with callbacks through [`BufferState`].
pub struct BufferedEmitter {
    /// Shared mutable buffering state.
    state: Arc<Mutex<BufferState>>,
    /// Underlying rustc emitter.
    inner: Box<DynEmitter>,
    /// Source map exposed through the `Emitter` trait without locking.
    sm: Option<Arc<SourceMap>>,
    /// Color capability of the wrapped emitter.
    color: bool,
    /// Explain capability of the wrapped emitter.
    explain: bool,
}

impl BufferedEmitter {
    /// Build the rustc-facing emitter wrapping `inner`.
    pub fn install(
        state: Arc<Mutex<BufferState>>,
        inner: Box<DynEmitter>,
        sm: Option<Arc<SourceMap>>,
    ) -> Self {
        let color = inner.supports_color();
        let explain = inner.should_show_explain();
        Self {
            state,
            inner,
            sm,
            color,
            explain,
        }
    }
}

impl Emitter for BufferedEmitter {
    fn emit_diagnostic(&mut self, diag: DiagInner) {
        if SUPPRESS_INCIDENTAL.load(Ordering::Relaxed) && !is_dtt_diagnostic(&diag) {
            return;
        }
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.flush_requested {
            state.flush_requested = false;
            state.passthrough = true;
            let pending = std::mem::take(&mut state.pending);
            drop(state);
            for pending_diag in pending {
                self.inner.emit_diagnostic(pending_diag);
            }
            return;
        }
        if state.passthrough {
            drop(state);
            self.inner.emit_diagnostic(diag);
        } else {
            state.pending.push(diag);
        }
    }

    fn supports_color(&self) -> bool {
        self.color
    }

    fn should_show_explain(&self) -> bool {
        self.explain
    }

    fn source_map(&self) -> Option<&SourceMap> {
        self.sm.as_deref()
    }
}

/// Install `inner` into the buffered rustc-facing emitter.
pub fn install_emitter(
    state: &Arc<Mutex<BufferState>>,
    inner: Box<DynEmitter>,
    sm: Option<Arc<SourceMap>>,
) -> BufferedEmitter {
    BufferedEmitter::install(state.clone(), inner, sm)
}

/// Drop buffered diagnostics whose primary span is contained in one of
/// `spans`, returning the number of dropped error-level diagnostics.
pub fn drop_diagnostics_in_spans(
    state: &Arc<Mutex<BufferState>>,
    spans: &[Span],
) -> usize {
    let mut state = state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut dropped_errors = 0usize;
    state.pending.retain(|diag| {
        let contained = diag.span.primary_span().is_some_and(|span| {
            spans
                .iter()
                .any(|outer| span.lo() >= outer.lo() && span.hi() <= outer.hi())
        });
        if contained {
            if is_error_diagnostic(diag) {
                dropped_errors += 1;
            }
            false
        } else {
            true
        }
    });
    dropped_errors
}

/// Ask the installed buffered emitter to forward every pending diagnostic to
/// its inner emitter and enable immediate passthrough for later diagnostics.
pub fn flush_all(state: &Arc<Mutex<BufferState>>, dcx: DiagCtxtHandle<'_>) {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .flush_requested = true;
    let _ = dcx.emit_diagnostic(DiagInner::new(Level::Note, String::from("")));
}
