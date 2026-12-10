//! Phase 3 — Diagnostic `Emitter` wrapper (`DttEmitter`).
//!
//! Installed via `Callbacks::config` so any remaining rustc `analysis` errors
//! (primarily concrete userspace `AssertEq` mismatches, external `Apply`/`Call`
//! mismatches, or `E0603` private `seal` access) get crisp `[dtt]` surface
//! context notes and cleaned-up DTT paths.

use std::sync::atomic::{AtomicBool, Ordering};

use rustc_errors::annotate_snippet_emitter_writer::AnnotateSnippetEmitter;
use rustc_errors::emitter::Emitter;
use rustc_errors::{DiagInner, DiagMessage, Level, MultiSpan, Style, Subdiag};
use rustc_span::source_map::SourceMap;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic, Severity};
use crate::pretty;

/// When set, the proactive Phase 2 passes drop incidental compiler
/// diagnostics triggered by inspection queries and render only `[dtt]`
/// diagnostics.
pub(crate) static SUPPRESS_INCIDENTAL: AtomicBool = AtomicBool::new(false);

/// Restores the incidental-diagnostic flag when dropped, including on unwind.
struct SuppressGuard {
    /// The flag value to restore.
    previous: bool,
}

impl Drop for SuppressGuard {
    fn drop(&mut self) {
        SUPPRESS_INCIDENTAL.store(self.previous, Ordering::Relaxed);
    }
}

/// Run `f` with incidental compiler diagnostics suppressed.
pub(crate) fn with_incidental_suppressed<T>(f: impl FnOnce() -> T) -> T {
    let _guard = SuppressGuard {
        previous: SUPPRESS_INCIDENTAL.swap(true, Ordering::Relaxed),
    };
    f()
}

/// A classified Phase 3 diagnostic with its structured counterpart.
struct Classified {
    /// The structured DTT failure mode.
    kind: DiagKind,
    /// The `[dtt]` note appended to the rustc diagnostic.
    note: String,
    /// The expected DTT term, when the failure names one.
    expected: Option<String>,
    /// The found DTT term, when the failure names one.
    found: Option<String>,
}

/// Wrapper emitter augmenting Phase 3 rustc diagnostics with `[dtt]` surface
/// context notes and recording structured [`DttDiagnostic`]s.
pub struct DttEmitter {
    /// Underlying rustc snippet emitter.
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
        "E0277" if text.contains("AssertEq") => {
            let (expected, found) = parse_assert_eq(&text);
            Some(Classified {
                kind: DiagKind::AssertEqMismatch,
                note: format!(
                    "[dtt] definitional equality failed: the normalized LHS and RHS are not equal\n      {}",
                    extract_assert_eq_summary(&text)
                ),
                expected,
                found,
            })
        }
        "E0277" if text.contains("Sealed") || text.contains("Gate") => Some(Classified {
            kind: DiagKind::ClosedWorldViolation,
            note:
                "[dtt] closed domain violation: external types cannot implement a sealed DTT domain"
                    .to_string(),
            expected: None,
            found: None,
        }),
        "E0603" if text.contains("seal") => Some(Classified {
            kind: DiagKind::SealPrivacy,
            note: "[dtt] domain seal privacy: `formation::seal` is private to prevent rogue inhabitants"
                .to_string(),
            expected: None,
            found: None,
        }),
        "E0046" if text.contains("Matcher") => Some(Classified {
            kind: DiagKind::MissingMatchArm,
            note: "[dtt] non-exhaustive match: the generated `Matcher` record is missing a constructor arm"
                .to_string(),
            expected: None,
            found: None,
        }),
        "E0277"
            if text.contains("CanCall")
                || text.contains("AsTrait")
                || text.contains("InputArgs")
                || text.contains(": Domain") =>
        {
            Some(Classified {
                kind: DiagKind::CallMismatch,
                note: "[dtt] DTT call/signature mismatch: check argument domain bounds and signature types"
                    .to_string(),
                expected: None,
                found: None,
            })
        }
        "E0271" if text.contains("CanCall") => Some(Classified {
            kind: DiagKind::CallMismatch,
            note: "[dtt] DTT call result mismatch: the `CanCall::Out` result does not match the required domain"
                .to_string(),
            expected: None,
            found: None,
        }),
        "E0271" if text.contains("InferType") => Some(Classified {
            kind: DiagKind::InferTypeMismatch,
            note: "[dtt] DTT type mismatch: inferred `InferType::Type` did not match the expected domain `AsType`"
                .to_string(),
            expected: None,
            found: None,
        }),
        "E0275"
            if text.contains("ComputeBlock")
                || text.contains("CanCall")
                || text.contains("ImplCompute") =>
        {
            Some(Classified {
                kind: DiagKind::SolverOverflow,
                note: "[dtt] trait-solver overflow during DTT reduction".to_string(),
                expected: None,
                found: None,
            })
        }
        _ => None,
    }
}

/// Extract a cleaned-up single-line summary of an `AssertEq` bound error,
/// preferring the full normalized types from rustc's `is not implemented for`
/// help line and folding them back into surface syntax.
fn extract_assert_eq_summary(text: &str) -> String {
    let mut fallback = None;
    for line in text.lines() {
        if line.contains("AssertEq<") {
            let pretty = pretty::pretty_dtt_string(line.trim());
            if line.contains("is not implemented for") {
                return pretty;
            }
            fallback.get_or_insert(pretty);
        }
    }
    fallback.unwrap_or_else(|| "check the two normalized DTT terms above".to_string())
}

/// Map a rustc diagnostic `Level` onto the structured [`Severity`].
fn severity_of(level: Level) -> Severity {
    match level {
        Level::Warning | Level::ForceWarning => Severity::Warning,
        Level::Note | Level::OnceNote | Level::Help | Level::OnceHelp => Severity::Note,
        _ => Severity::Error,
    }
}

/// Extract the pretty-printed RHS of the first `AssertEq<...>` in `line`.
fn assert_eq_rhs(line: &str) -> Option<String> {
    let marker = line.find("AssertEq<")?;
    let open = marker + "AssertEq".len();
    let close = pretty::matching_angle_str(line, open)?;
    Some(pretty::pretty_dtt_string(line[open + 1..close].trim()))
}

/// Parse the `expected` (RHS) and `found` (LHS) terms of an `AssertEq` failure.
///
/// The full normalized types appear in rustc's `... is not implemented for ...`
/// help line, so that line is preferred over the abbreviated main message.
fn parse_assert_eq(text: &str) -> (Option<String>, Option<String>) {
    for line in text.lines() {
        if !line.contains("AssertEq<") || !line.contains("is not implemented for `") {
            continue;
        }
        let Some(rhs) = assert_eq_rhs(line) else {
            continue;
        };
        let marker = "is not implemented for `";
        let Some(lhs_start) = line.find(marker).map(|i| i + marker.len()) else {
            continue;
        };
        let Some(lhs_end) = line[lhs_start..].find('`') else {
            continue;
        };
        let lhs = pretty::pretty_dtt_string(line[lhs_start..lhs_start + lhs_end].trim());
        return (Some(rhs), Some(lhs));
    }

    for line in text.lines() {
        if !line.contains("AssertEq<") {
            continue;
        }
        let Some(rhs) = assert_eq_rhs(line) else {
            continue;
        };
        let marker = "the trait bound `";
        let Some(lhs_start) = line.find(marker).map(|i| i + marker.len()) else {
            continue;
        };
        let Some(colon) = line[lhs_start..].find(": AssertEq<") else {
            continue;
        };
        let lhs = pretty::pretty_dtt_string(line[lhs_start..lhs_start + colon].trim());
        return (Some(rhs), Some(lhs));
    }
    (None, None)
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
            if let Some(expected) = classified.expected {
                d.expected = Some(expected);
            }
            if let Some(found) = classified.found {
                d.found = Some(found);
            }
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

#[cfg(test)]
mod tests {
    use super::parse_assert_eq;

    #[test]
    fn parses_full_assert_eq_help_line() {
        let text = "the trait bound `Cons<AsType, Zero, Cons<AsType, Succ<Succ<Zero>>, _>>: AssertEq<_>` is not satisfied\n\
                    the trait `du_t3::AssertEq<du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Zero, du_t3_corpus::List::Nil<du_t3_corpus::Nat::AsType>>>>` is not implemented for `Cons<AsType, Zero, _>`\n";
        let (expected, found) = parse_assert_eq(text);
        assert_eq!(
            expected.as_deref(),
            Some("du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Zero, du_t3_corpus::List::Nil<du_t3_corpus::Nat::AsType>>")
        );
        assert_eq!(found.as_deref(), Some("Cons<AsType, Zero, _>"));
    }
}
