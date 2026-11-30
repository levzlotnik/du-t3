//! Phase 3 — Diagnostic `Emitter` wrapper (`DttEmitter`).
//!
//! Installed via `Callbacks::config` so any remaining rustc `analysis` errors
//! (primarily concrete userspace `AssertEq` mismatches, external `Apply`/`Call`
//! mismatches, or `E0603` private `seal` access) get crisp `[dtt]` surface
//! context notes and cleaned-up DTT paths.

use rustc_errors::annotate_snippet_emitter_writer::AnnotateSnippetEmitter;
use rustc_errors::emitter::Emitter;
use rustc_errors::{DiagInner, DiagMessage, Level, MultiSpan, Style, Subdiag};
use rustc_span::source_map::SourceMap;

use crate::compat;

/// Wrapper emitter augmenting Phase 3 rustc diagnostics with `[dtt]` surface
/// context notes.
pub struct DttEmitter {
    /// Underlying rustc snippet emitter.
    inner: AnnotateSnippetEmitter,
}

impl DttEmitter {
    /// Wrap a standard `AnnotateSnippetEmitter`.
    pub fn new(inner: AnnotateSnippetEmitter) -> Self {
        Self { inner }
    }

    /// Classify a diagnostic against known DTT failure modes and return a
    /// concise `[dtt]` note when applicable.
    fn classify(&self, diag: &DiagInner) -> Option<String> {
        let code = diag.code.map(|c| c.to_string())?;
        let text = compat::diag_plain_text(diag);
        match code.as_str() {
            "E0277" if text.contains("AssertEq") => Some(format!(
                "[dtt] definitional equality failed: the normalized LHS and RHS are not equal\n      {}",
                extract_assert_eq_summary(&text)
            )),
            "E0277" if text.contains("Sealed") || text.contains("Gate") => Some(
                "[dtt] closed domain violation: external types cannot implement a sealed DTT domain"
                    .to_string(),
            ),
            "E0603" if text.contains("seal") => Some(
                "[dtt] domain seal privacy: `formation::seal` is private to prevent rogue inhabitants"
                    .to_string(),
            ),
            "E0277" if text.contains("Eval") || text.contains("AsTrait") => Some(
                "[dtt] DTT call/signature mismatch: check argument domain bounds and signature types"
                    .to_string(),
            ),
            "E0271" if text.contains("InferType") => Some(
                "[dtt] DTT type mismatch: inferred `InferType::Type` did not match the expected domain `AsType`"
                    .to_string(),
            ),
            "E0275" if text.contains("ComputeBlock") || text.contains("Eval") => Some(
                "[dtt] trait-solver overflow during DTT reduction".to_string(),
            ),
            _ => None,
        }
    }
}

/// Extract a cleaned-up single-line summary of an `AssertEq` bound error,
/// stripping internal `::intro::` / `::formation::` module segments.
fn extract_assert_eq_summary(text: &str) -> String {
    for line in text.lines() {
        if line.contains("AssertEq<") {
            return compat::format_dtt_string(line.trim());
        }
    }
    "check the two normalized DTT terms above".to_string()
}

impl Emitter for DttEmitter {
    fn emit_diagnostic(&mut self, mut diag: DiagInner) {
        if let Some(hint) = self.classify(&diag) {
            diag.children.push(Subdiag {
                level: Level::Note,
                messages: vec![(DiagMessage::from(hint), Style::NoStyle)],
                span: MultiSpan::new(),
            });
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
