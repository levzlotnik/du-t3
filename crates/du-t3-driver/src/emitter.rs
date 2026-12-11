//! Phase 3 — Diagnostic `Emitter` wrapper (`DttEmitter`).
//!
//! Installed via `Callbacks::config` so any remaining rustc `analysis` errors
//! (primarily concrete userspace `IsDefEq` mismatches, external `Call`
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
        "E0271" | "E0277" if text.contains("IsDefEq") => {
            let (expected, found) = parse_def_eq(&text);
            let summary = match (&expected, &found) {
                (Some(exp), Some(fnd)) => format!("expected `{exp}`, found `{fnd}`"),
                _ => extract_def_eq_summary(&text),
            };
            Some(Classified {
                kind: DiagKind::AssertEqMismatch,
                note: format!(
                    "[dtt] definitional equality failed: the normalized LHS and RHS are not equal\n      {summary}"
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
                || text.contains("ReturnCheck")
                || text.contains("ArmCheck")
                || text.contains("__DttEvalOut")
                || text.contains("Eval") =>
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
        "E0271" if text.contains("__DttEvalOut") || text.contains("Eval") => Some(Classified {
            kind: DiagKind::CallMismatch,
            note: "[dtt] DTT normalization mismatch: the `Eval::__DttEvalOut` result does not match the expected type"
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
                || text.contains("Eval") =>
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

/// Extract a cleaned-up single-line summary of an `IsDefEq` bound error,
/// preferring the full normalized types from rustc's `expected ... found ...`
/// or `IsDefEq<...>` line and folding them back into surface syntax.
fn extract_def_eq_summary(text: &str) -> String {
    let mut fallback = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.contains("IsDefEq<") {
            let pretty = pretty::pretty_dtt_string(trimmed);
            if trimmed.contains("required for") || trimmed.contains("is not implemented for") {
                return pretty;
            }
            fallback.get_or_insert(pretty);
        } else if trimmed.starts_with("type mismatch resolving") {
            fallback.get_or_insert_with(|| pretty::pretty_dtt_string(trimmed));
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

/// Extract the pretty-printed RHS of the first `IsDefEq<...>` in `line`.
fn def_eq_rhs(line: &str) -> Option<String> {
    let marker = line.find("IsDefEq<")?;
    let open = marker + "IsDefEq".len();
    let close = pretty::matching_angle_str(line, open)?;
    Some(pretty::pretty_dtt_string(line[open + 1..close].trim()))
}

/// Extract a backtick-quoted type immediately after `prefix` inside `s`.
fn backtick_after<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let start = s.find(prefix)? + prefix.len();
    let rest = &s[start..];
    let tick = rest.find('`')?;
    let inner = &rest[tick + 1..];
    let end = inner.find('`')?;
    Some(inner[..end].trim())
}

/// Extract untruncated `(expected, found)` types from rustc's `.long-type-*.txt`
/// file when rustc truncated the inline diagnostic note.
fn parse_long_type_file(text: &str) -> Option<(String, String)> {
    let marker = "the full name for the type has been written to '";
    let start = text.find(marker)? + marker.len();
    let end = text[start..].find('\'')?;
    let path = &text[start..start + end];
    let content = std::fs::read_to_string(path).ok()?;
    let lines: Vec<&str> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for (idx, line) in lines.iter().enumerate() {
        if let Some(rhs) = def_eq_rhs(line) {
            if let Some(lhs_raw) = lines[..idx]
                .iter()
                .rev()
                .find(|prev| !prev.contains("==") && !prev.contains("IsDefEq<"))
            {
                return Some((rhs, pretty::pretty_dtt_string(lhs_raw)));
            }
        }
    }
    for line in &lines {
        if let Some((lhs_part, rhs_part)) = line.split_once("==") {
            let exp_raw = lhs_part
                .trim()
                .strip_prefix('<')
                .and_then(|s| s.split_once(" as "))
                .map(|(ty, _)| ty.trim())
                .unwrap_or_else(|| lhs_part.trim());
            let found_raw = rhs_part.trim();
            if !exp_raw.is_empty() && !found_raw.is_empty() {
                return Some((
                    pretty::pretty_dtt_string(exp_raw),
                    pretty::pretty_dtt_string(found_raw),
                ));
            }
        }
    }
    None
}

/// Whether a rendered type fragment was truncated by rustc's short-type printer.
fn is_truncated(s: &str) -> bool {
    s.contains("...") || s.contains(", _") || s.contains("<_") || s.contains("_>")
}

/// Parse the `expected` (RHS) and `found` (LHS) terms of an `IsDefEq` failure.
///
/// Prefers the untruncated `.long-type-*.txt` dump when rustc shortened the
/// inline diagnostic, then untruncated `expected` / `found` or `required for`
/// lines, falling back to inline lines if all candidates were truncated.
fn parse_def_eq(text: &str) -> (Option<String>, Option<String>) {
    if let Some((expected, found)) = parse_long_type_file(text) {
        return (Some(expected), Some(found));
    }

    let mut fallback: Option<(String, String)> = None;

    for line in text.lines() {
        if line.contains("expected ") && line.contains("found ") {
            if let (Some(exp_raw), Some(found_raw)) =
                (backtick_after(line, "expected "), backtick_after(line, "found "))
            {
                let pair = (
                    pretty::pretty_dtt_string(exp_raw),
                    pretty::pretty_dtt_string(found_raw),
                );
                if !is_truncated(&pair.0) && !is_truncated(&pair.1) {
                    return (Some(pair.0), Some(pair.1));
                }
                fallback.get_or_insert(pair);
            }
        }
    }

    for line in text.lines() {
        if line.contains("IsDefEq<") && line.contains("required for `") {
            if let (Some(rhs), Some(lhs_raw)) = (def_eq_rhs(line), backtick_after(line, "required for "))
            {
                let pair = (rhs, pretty::pretty_dtt_string(lhs_raw));
                if !is_truncated(&pair.0) && !is_truncated(&pair.1) {
                    return (Some(pair.0), Some(pair.1));
                }
                fallback.get_or_insert(pair);
            }
        }
    }

    for line in text.lines() {
        if !line.contains("IsDefEq<") || !line.contains("is not implemented for `") {
            continue;
        }
        let Some(rhs) = def_eq_rhs(line) else {
            continue;
        };
        let Some(lhs_raw) = backtick_after(line, "is not implemented for ") else {
            continue;
        };
        let pair = (rhs, pretty::pretty_dtt_string(lhs_raw));
        if !is_truncated(&pair.0) && !is_truncated(&pair.1) {
            return (Some(pair.0), Some(pair.1));
        }
        fallback.get_or_insert(pair);
    }

    for line in text.lines() {
        if !line.contains("IsDefEq<") {
            continue;
        }
        let Some(rhs) = def_eq_rhs(line) else {
            continue;
        };
        let marker = "the trait bound `";
        let Some(lhs_start) = line.find(marker).map(|i| i + marker.len()) else {
            continue;
        };
        let Some(colon) = line[lhs_start..].find(": IsDefEq<") else {
            continue;
        };
        let lhs = pretty::pretty_dtt_string(line[lhs_start..lhs_start + colon].trim());
        let pair = (rhs, lhs);
        if !is_truncated(&pair.0) && !is_truncated(&pair.1) {
            return (Some(pair.0), Some(pair.1));
        }
        fallback.get_or_insert(pair);
    }

    match fallback {
        Some((exp, fnd)) => (Some(exp), Some(fnd)),
        None => (None, None),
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
    use super::parse_def_eq;

    #[test]
    fn parses_full_is_def_eq_required_for_line() {
        let text = "type mismatch resolving `<Cons<AsType, Zero, _> as Eval>::__DttEvalOut == Cons<AsType, Zero, _>`\n\
                    required for `Cons<AsType, Zero, _>` to implement `du_t3::IsDefEq<du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Zero, du_t3_corpus::List::Nil<du_t3_corpus::Nat::AsType>>>`\n";
        let (expected, found) = parse_def_eq(text);
        assert_eq!(
            expected.as_deref(),
            Some(
                "du_t3_corpus::List::Cons<du_t3_corpus::Nat::AsType, du_t3_corpus::Nat::Zero, du_t3_corpus::List::Nil<du_t3_corpus::Nat::AsType>>"
            )
        );
        assert_eq!(found.as_deref(), Some("Cons<AsType, Zero, _>"));
    }
}
