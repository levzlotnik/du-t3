//! Phase 3 — `DttEmitter` diagnostic enrichment wrapper for rustc's own
//! `analysis` pass.
//!
//! Phase 2A and Phase 2B preempt all structural and solver-level DTT errors
//! directly from `TyCtxt<'tcx>` and `Program<'tcx>`. Remaining diagnostics
//! emitted by rustc during `analysis` (external call mismatches, seal privacy
//! `E0603`, solver overflow `E0275`, or non-body `IsDefEq` obligations) flow
//! through `DttEmitter`, which appends a concise `[dtt]` note and records a
//! structured [`DttDiagnostic`] in the shared [`DiagSink`].

use std::sync::atomic::{AtomicBool, Ordering};

use rustc_errors::annotate_snippet_emitter_writer::AnnotateSnippetEmitter;
use rustc_errors::emitter::Emitter;
use rustc_errors::{DiagInner, DiagMessage, Level, MultiSpan, Style, Subdiag};
use rustc_span::source_map::SourceMap;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic, Severity};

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

/// Classification outcome for one rustc `analysis` diagnostic.
struct Classified {
    kind: DiagKind,
    note: String,
}

/// Emitter wrapper appending a `[dtt]` domain note to recognized rustc error
/// codes and pushing structured [`DttDiagnostic`] records into `sink`.
pub struct DttEmitter {
    /// Underlying standard rustc snippet emitter.
    inner: AnnotateSnippetEmitter,
    /// Shared structured diagnostic sink.
    sink: DiagSink,
}

impl DttEmitter {
    /// Wrap a standard `AnnotateSnippetEmitter` and share `sink`.
    pub fn new(inner: AnnotateSnippetEmitter, sink: DiagSink) -> Self {
        Self { inner, sink }
    }
}

/// Classify a diagnostic against known DTT failure modes.
fn classify(diag: &DiagInner) -> Option<Classified> {
    let code = diag.code.map(|c| c.to_string())?;
    let text = compat::diag_plain_text(diag);
    match code.as_str() {
        "E0271" | "E0277" if text.contains("IsDefEq") => Some(Classified {
            kind: DiagKind::AssertEqMismatch,
            note: "[dtt] definitional equality failed: the normalized LHS and RHS are not equal"
                .to_string(),
        }),
        "E0277" if text.contains("Sealed") || text.contains("Gate") => Some(Classified {
            kind: DiagKind::ClosedWorldViolation,
            note:
                "[dtt] closed domain violation: external types cannot implement a sealed DTT domain"
                    .to_string(),
        }),
        "E0603" if text.contains("seal") => Some(Classified {
            kind: DiagKind::SealPrivacy,
            note: "[dtt] domain seal privacy: `formation::seal` is private to prevent rogue inhabitants"
                .to_string(),
        }),
        "E0046" if text.contains("Matcher") || text.contains("BRecStep") => Some(Classified {
            kind: DiagKind::MissingMatchArm,
            note: "[dtt] non-exhaustive match: the generated matcher record is missing a constructor arm"
                .to_string(),
        }),
        "E0277" if text.contains("BelowLookup") => Some(Classified {
            kind: DiagKind::NonTermination,
            note: "[dtt] non-structural recursive call rejected by course-of-values `below`"
                .to_string(),
        }),
        "E0277"
            if text.contains("Value")
                || text.contains("Canonical")
                || text.contains("Term")
                || text.contains("ReturnCheck")
                || text.contains("ArmCheck")
                || text.contains("LargeInfer")
                || text.contains("__NF")
                || text.contains("HasEval")
                || text.contains("__CanCall")
                || text.contains("NormalForm") =>
        {
            Some(Classified {
                kind: DiagKind::CallMismatch,
                note: "[dtt] DTT call/signature mismatch: check argument domain bounds and signature types"
                    .to_string(),
            })
        }
        "E0271" if text.contains("__NF") || text.contains("HasEval") || text.contains("NormalForm") => Some(Classified {
            kind: DiagKind::CallMismatch,
            note: "[dtt] DTT normalization mismatch: the `HasEval::__NF` result does not match the expected type"
                .to_string(),
        }),
        "E0271" if text.contains("InferType") => Some(Classified {
            kind: DiagKind::InferTypeMismatch,
            note: "[dtt] DTT type mismatch: inferred `InferType::Type` did not match the expected domain `AsType`"
                .to_string(),
        }),
        "E0275"
            if text.contains("ComputeBlock")
                || text.contains("HasEval")
                || text.contains("NormalForm")
                || text.contains("__CanCall")
                || text.contains("Elim") =>
        {
            Some(Classified {
                kind: DiagKind::SolverOverflow,
                note: "[dtt] trait-solver overflow during DTT reduction".to_string(),
            })
        }
        _ => None,
    }
}

/// Map a rustc diagnostic `Level` onto the structured [`Severity`].
fn severity_of(level: Level) -> Severity {
    match level {
        Level::Warning | Level::ForceWarning => Severity::Warning,
        Level::Note | Level::OnceNote | Level::Help | Level::OnceHelp => Severity::Note,
        _ => Severity::Error,
    }
}

impl Emitter for DttEmitter {
    fn emit_diagnostic(&mut self, mut diag: DiagInner) {
        if SUPPRESS_INCIDENTAL.load(Ordering::Relaxed)
            && !diag
                .messages
                .iter()
                .any(|(message, _)| message.as_str().is_some_and(|text| text.contains("[dtt]")))
        {
            return;
        }
        let primary = diag.span.primary_span();
        if let Some(classified) = classify(&diag) {
            let note = classified.note.clone();
            let severity = severity_of(diag.level());
            diag.children.push(Subdiag {
                level: Level::Note,
                messages: vec![(DiagMessage::from(note.clone()), Style::NoStyle)],
                span: MultiSpan::new(),
            });
            let span = self
                .inner
                .source_map()
                .and_then(|sm| primary.and_then(|sp| diag::span_info(sm, sp)));
            let mut d = DttDiagnostic::new(classified.kind, severity, note);
            d.span = span;
            self.sink.push(d);
        }
        self.inner.emit_diagnostic(diag);
    }

    fn supports_color(&self) -> bool {
        self.inner.supports_color()
    }

    fn should_show_explain(&self) -> bool {
        self.inner.should_show_explain()
    }

    fn source_map(&self) -> Option<&SourceMap> {
        self.inner.source_map()
    }
}
