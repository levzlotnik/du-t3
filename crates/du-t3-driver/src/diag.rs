//! Structured DTT diagnostics and their in-memory collector.
//!
//! The data model here is deliberately independent of `rustc_private`: Phase
//! 3.3 (MCP) and Phase 3.4 (LSP) in `cargo-du-t3` serialize exactly these
//! types directly over their wire protocols, so no compiler-internal type ever
//! leaks across the boundary. Only the `span_info` helper is gated behind the
//! `driver` feature, because it converts a rustc `Span` through the compiler's
//! `SourceMap`.
//!
//! Collection is entirely in memory: the driver's `run_collecting` entry point
//! returns a `Vec<DttDiagnostic>` straight from the [`DiagSink`], with no
//! subprocess and no temporary JSON files.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// Severity of a DTT diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// A hard error that prevents the crate from compiling.
    Error,
    /// A warning that does not stop compilation.
    Warning,
    /// An informational note.
    Note,
}

/// The DTT failure mode a diagnostic represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DiagKind {
    /// A `match` is missing one or more constructor arms.
    MissingMatchArm,
    /// A constructor appears more than once in a `match`.
    DuplicateMatchArm,
    /// An indexed `match` omits an explicit `Idx = ...` ATB binding.
    MissingAtb,
    /// An arm names a constructor that does not belong to the scrutinee domain.
    WrongArmConstructor,
    /// A pattern variable carries a bound the constructor does not declare.
    ArmBoundMismatch,
    /// A `zstruct` literal omits a required item.
    IncompleteStructLiteral,
    /// A closed-world domain has a rogue `InferType` / `Gate` / `Sealed` impl.
    ClosedWorldViolation,
    /// A private domain seal is named from downstream code.
    SealPrivacy,
    /// Size-Change Termination found a cycle with no strict descent.
    NonTermination,
    /// A `ComputeBlock` `let` binding has the wrong DTT type.
    LetBoundMismatch,
    /// An expression scrutinee has the wrong DTT type.
    ScrutineeTypeMismatch,
    /// A `zstruct` literal field has the wrong DTT type.
    StructFieldTypeMismatch,
    /// A `zfn` arm / body return expression has the wrong DTT type.
    ReturnTypeMismatch,
    /// A concrete `IsDefEq` definitional-equality obligation failed.
    AssertEqMismatch,
    /// A DTT call / signature `CanCall`, `Eval`, `ReturnCheck`, or `ArmCheck` obligation failed.
    CallMismatch,
    /// An `InferType` / `AsType` projection mismatch surfaced from rustc.
    InferTypeMismatch,
    /// The trait solver overflowed while reducing a DTT term.
    SolverOverflow,
    /// An unfinished named typed hole (`?name`) inside a `zfn`.
    TypedHole,
    /// A domain or compute block violates the required uniform DTT ABI (e.g. missing `HasElim`).
    MalformedDomain,
}

/// One local binding in scope at a named typed hole (`?name`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct HoleContextEntry {
    /// Variable or lifetime name (`N`, `P`, `Self`, `'a`, ...).
    pub name: String,
    /// Rendered maximal trait or lifetime bounds in clean DTT syntax.
    pub bounds: Vec<String>,
}

/// Structural site where a named typed hole (`?name`) appears inside its
/// enclosing `zfn`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct HoleSiteView {
    /// Structural role (`"zfn_body"`, `"match_arm"`, `"match_scrutinee"`,
    /// `"let_rhs"`, `"block_tail"`, `"struct_field"`, `"struct_type_arg"`).
    pub kind: String,
    /// Pretty-printed enclosing expression containing `?name`.
    pub enclosing_expr: String,
}

/// Backwards-inferred obligations for a named typed hole (`?name`), split into
/// direct maximal bounds on `?name` itself and residual indirect bounds on
/// enclosing super-expressions.
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct GoalView {
    /// Maximal elements of the trait-implication meet-semilattice on `?name`.
    pub direct: Vec<String>,
    /// Additional irreducible trait bounds on super-expressions containing `?name`
    /// (e.g. `"(): TNat::Add::CanCall<?add_arg, MPrev>"`).
    pub indirect: Vec<String>,
}

/// Solver-validated fill suggestions for a named typed hole (`?name`).
#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct SuggestionsView {
    /// In-scope bindings from `context` whose bounds satisfy `goal.direct`.
    pub in_scope: Vec<String>,
    /// Compatible domain constructors, struct-literal skeletons, or attached `zfn`s.
    pub constructors: Vec<String>,
    /// Callable `zfn` templates whose return bound matches `goal.direct`.
    pub functions: Vec<String>,
}

/// Complete serializable inspection view of one named typed hole (`?name`),
/// projected from the deep-embedded `'tcx` `holes::HoleInfo`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct HoleInfoView {
    /// Hole identifier (`name` from `?name`).
    pub name: String,
    /// Enclosing top-level `zfn` path (e.g. `Mul` or `TNat::Mul`).
    pub owner: String,
    /// Exact source span of `?name`, when available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
    /// Structural site and enclosing expression, when resolved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<HoleSiteView>,
    /// Local bindings in scope at the hole site, in declaration order.
    pub context: Vec<HoleContextEntry>,
    /// Backwards-inferred direct + indirect trait obligations.
    pub goal: GoalView,
    /// Solver-validated replacement suggestions.
    pub suggestions: SuggestionsView,
}

/// A 1-based source span (both start and end positions are 1-based).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct SpanInfo {
    /// Source file path exactly as rustc reports it (remapped when configured).
    pub file: String,
    /// 1-based start line.
    pub line: usize,
    /// 1-based start column.
    pub col: usize,
    /// 1-based end line.
    pub end_line: usize,
    /// 1-based end column.
    pub end_col: usize,
}

/// A paste-ready replacement the caller can apply at the diagnostic's span.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct Suggestion {
    /// Human-readable description of what the replacement does.
    pub label: String,
    /// The replacement text, ready to paste into the surface program.
    pub replacement: String,
}

/// One structured DTT diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "driver", derive(schemars::JsonSchema))]
pub struct DttDiagnostic {
    /// The DTT failure mode.
    pub kind: DiagKind,
    /// The diagnostic severity.
    pub severity: Severity,
    /// The primary message.
    pub message: String,
    /// The primary source span, when one is available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
    /// The expected DTT term or bound, when meaningful.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// The found DTT term or inferred type, when meaningful.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// A paste-ready fix, when one can be synthesized.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<Suggestion>,
    /// A short help line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// Additional notes (for example an SCT cycle path).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub notes: Vec<String>,
}

impl DttDiagnostic {
    /// Start a diagnostic with the given kind, severity, and message.
    pub fn new(kind: DiagKind, severity: Severity, message: impl Into<String>) -> Self {
        Self {
            kind,
            severity,
            message: message.into(),
            span: None,
            expected: None,
            found: None,
            suggestion: None,
            help: None,
            notes: Vec::new(),
        }
    }

    /// Start an error-severity diagnostic.
    pub fn error(kind: DiagKind, message: impl Into<String>) -> Self {
        Self::new(kind, Severity::Error, message)
    }

    /// Attach a source span.
    pub fn with_span(mut self, span: Option<SpanInfo>) -> Self {
        self.span = span;
        self
    }

    /// Attach the expected DTT term.
    pub fn with_expected(mut self, expected: impl Into<String>) -> Self {
        self.expected = Some(expected.into());
        self
    }

    /// Attach the found DTT term.
    pub fn with_found(mut self, found: impl Into<String>) -> Self {
        self.found = Some(found.into());
        self
    }

    /// Attach a paste-ready suggestion.
    pub fn with_suggestion(mut self, label: impl Into<String>, replacement: impl Into<String>) -> Self {
        self.suggestion = Some(Suggestion {
            label: label.into(),
            replacement: replacement.into(),
        });
        self
    }

    /// Attach a help line.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Attach additional notes.
    pub fn with_notes(mut self, notes: Vec<String>) -> Self {
        self.notes = notes;
        self
    }
}

/// A thread-safe, zero-I/O collector for [`DttDiagnostic`]s.
///
/// Clones share the same underlying buffer, so the callback thread and the
/// caller that joins it both observe the same diagnostics in emission order.
/// Nothing is ever written to disk or to a subprocess pipe: `run_collecting`
/// hands the collected `Vec<DttDiagnostic>` straight back to the caller.
#[derive(Clone, Default)]
pub struct DiagSink {
    /// Shared, mutex-guarded diagnostics.
    diags: Arc<Mutex<Vec<DttDiagnostic>>>,
}

impl DiagSink {
    /// Create an empty in-memory sink.
    pub fn new() -> Self {
        Self::default()
    }

    /// Append a diagnostic to the in-memory buffer.
    pub fn push(&self, diag: DttDiagnostic) {
        let mut diags = self
            .diags
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        diags.push(diag);
    }

    /// Return a clone of every diagnostic pushed so far.
    pub fn snapshot(&self) -> Vec<DttDiagnostic> {
        let diags = self
            .diags
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        diags.clone()
    }

    /// Drain every diagnostic pushed so far, leaving the sink empty.
    pub fn take(&self) -> Vec<DttDiagnostic> {
        let mut diags = self
            .diags
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *diags)
    }
}

/// Convert a rustc `Span` into a 1-based [`SpanInfo`].
///
/// Dummy spans (macro-generated or synthetic) have no source location and
/// return `None`.
#[cfg(feature = "driver")]
pub fn span_info(sm: &rustc_span::source_map::SourceMap, span: rustc_span::Span) -> Option<SpanInfo> {
    if span.is_dummy() {
        return None;
    }
    let lo = sm.lookup_char_pos(span.lo());
    let hi = sm.lookup_char_pos(span.hi());
    Some(SpanInfo {
        file: lo
            .file
            .name
            .prefer_remapped_unconditionally()
            .to_string_lossy()
            .into_owned(),
        line: lo.line,
        col: lo.col.0 + 1,
        end_line: hi.line,
        end_col: hi.col.0 + 1,
    })
}
