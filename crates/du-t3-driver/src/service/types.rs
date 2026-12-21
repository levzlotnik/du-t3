//! Typed, serializable results returned by the in-process analysis service.
//!
//! Every type here is plain Rust data (no `rustc_private` handles), so the MCP
//! server, the language server, CLI queries, and direct library callers all
//! share exactly one result model serialized via `serde`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::diag::DttDiagnostic;

/// Named typed hole metadata and source spans attached to program items.
pub use crate::diag::{
    GoalView, HoleContextEntry, HoleInfoView, HoleSiteView, SpanInfo, SuggestionsView,
};

/// One constructor of a `zenum` domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CtorSummary {
    /// Constructor name.
    pub name: String,
    /// Paste-ready match-arm skeleton, for example `Succ<N: Nat::AsTrait> => ...`.
    pub arm_skeleton: String,
}

/// One discovered `zenum` domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZenumSummary {
    /// Fully qualified domain name (for example `fixture::Nat`).
    pub name: String,
    /// Declared type parameters.
    pub params: Vec<String>,
    /// Declared ATB index names (empty for non-indexed domains).
    pub indices: Vec<String>,
    /// Constructors in declaration order.
    pub ctors: Vec<CtorSummary>,
    /// Surface span of the domain, when available.
    pub span: Option<SpanInfo>,
}

/// One declared record item of a `zstruct`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructItemSummary {
    /// Item kind: `"type"`, `"const"`, or `"fn"`.
    pub kind: String,
    /// Item name.
    pub name: String,
    /// Whether the trait supplies a default body or value.
    pub has_default: bool,
}

/// One discovered `zstruct` domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZstructSummary {
    /// Fully qualified domain name.
    pub name: String,
    /// Declared type parameters.
    pub params: Vec<String>,
    /// Declared record items.
    pub items: Vec<StructItemSummary>,
    /// Whether the domain exposes the object-safe `AsDynTrait` view.
    pub has_dyn_trait: bool,
    /// Surface span of the domain, when available.
    pub span: Option<SpanInfo>,
}

/// One discovered `decl zfn` signature domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclZfnSummary {
    /// Fully qualified signature name.
    pub name: String,
    /// Declared type parameters.
    pub params: Vec<String>,
    /// The declared return bound, when one is recoverable.
    pub return_bound: Option<String>,
    /// Surface span of the signature, when available.
    pub span: Option<SpanInfo>,
}

/// One discovered `zfn`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZfnSummary {
    /// Fully qualified function name.
    pub name: String,
    /// `"zfn"` for a standalone clause-function.
    pub kind: String,
    /// First attached `decl zfn` signature name, if this function has an
    /// ad-hoc signature attachment.
    pub sig_name: Option<String>,
    /// All `decl zfn` signature names this function is attached to via
    /// `impl ... Zfn<...> as Sig<...>(...);`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attached_sigs: Vec<String>,
    /// Declared parameters.
    pub params: Vec<String>,
    /// The declared return bound, when one is recoverable.
    pub return_bound: Option<String>,
    /// Whether the function owns a `match`.
    pub is_matching: bool,
    /// The scrutinee domain name when the function owns a `match`.
    pub scrut_domain: Option<String>,
    /// Surface span of the function, when available.
    pub span: Option<SpanInfo>,
    /// Named typed holes (`?name`) declared inside this function, keyed by `hole_name`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub holes: BTreeMap<String, HoleInfoView>,
}

/// The complete DTT program discovered in one crate.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramSummary {
    /// Local crate name.
    pub crate_name: String,
    /// Discovered `zenum` domains.
    pub zenums: Vec<ZenumSummary>,
    /// Discovered `zstruct` domains.
    pub zstructs: Vec<ZstructSummary>,
    /// Discovered `decl zfn` signatures.
    pub decl_zfns: Vec<DeclZfnSummary>,
    /// Discovered `zfn` clause-functions.
    pub zfns: Vec<ZfnSummary>,
    /// All named typed holes across the crate, keyed by `"{fn_name}::{hole_name}"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub holes: BTreeMap<String, HoleInfoView>,
}

/// Alias for [`ProgramSummary`] representing one crate's DTT summary.
pub type CrateSummary = ProgramSummary;

/// The result of checking one crate with all Phase 2A/2B passes and rustc analysis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckCrateResult {
    /// Whether the crate passed every DTT and rustc check.
    pub ok: bool,
    /// Local crate name.
    pub crate_name: String,
    /// Structured diagnostics collected during the pass.
    pub diagnostics: Vec<DttDiagnostic>,
    /// Rendered rustc error messages when rustc reported errors not already
    /// classified into `diagnostics` (for example plain Rust `E0308`/`E0311`
    /// errors).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rustc_errors: Vec<String>,
}

/// The result of one full Cargo pipeline `cargo check` run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoCheckFullResult {
    /// Whether `cargo check` exited 0 without hitting the deadline.
    pub ok: bool,
    /// Exit code, or `None` when the process group was killed at the deadline.
    pub exit_code: Option<i32>,
    /// Tail of captured stdout (last 64 KiB, UTF-8 boundary safe).
    pub stdout_tail: String,
    /// Tail of captured stderr (last 64 KiB, UTF-8 boundary safe).
    pub stderr_tail: String,
}

/// The result of evaluating one type-level expression.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvalResult {
    /// Whether the query ran successfully.
    pub ok: bool,
    /// The input expression text.
    pub input: String,
    /// The evaluated normal form of the expression, when it reduced.
    pub normalized: Option<String>,
    /// The normalized `InferType::Type` of the expression, when it reduced.
    pub inferred_type: Option<String>,
    /// A clean error message when the query could not run.
    pub error: Option<String>,
}

/// The result of deciding definitional equality between two expressions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckEqResult {
    /// Whether the query ran successfully.
    pub ok: bool,
    /// Whether both expressions normalize to the same type.
    pub equal: bool,
    /// The left-hand input expression text.
    pub lhs: String,
    /// The right-hand input expression text.
    pub rhs: String,
    /// The normalized left-hand expression, when it reduced.
    pub lhs_normalized: Option<String>,
    /// The normalized right-hand expression, when it reduced.
    pub rhs_normalized: Option<String>,
    /// A clean error message when the query could not run.
    pub error: Option<String>,
}

/// The result of asking for the arms of a domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestArmsResult {
    /// The fully qualified domain name.
    pub domain: String,
    /// ATB index names of an indexed domain.
    pub indices: Vec<String>,
    /// A skeleton scrutinee hint.
    pub scrutinee_hint: Option<String>,
    /// Paste-ready arm skeletons.
    pub arms: Vec<String>,
    /// A complete `match` snippet ready to paste into a `zfn` body.
    pub snippet: String,
}

/// One ambient binding visible inside a function body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AmbientBinding {
    /// The parameter name.
    pub name: String,
    /// The parameter's rendered DTT bound.
    pub bound: String,
}

/// Rich hover information for one cursor position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoverInfo {
    /// A short title, for example `zfn Double` or a quoted expression.
    pub title: String,
    /// The DTT type or bound of the hovered item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dtt_type: Option<String>,
    /// The normalized form of a type-level expression, when it reduced.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized: Option<String>,
    /// Extra Markdown detail (params, constructors, ambient bindings, ...).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The surface span the hover covers, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
}

/// One inlay hint produced by the analysis pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InlayHintInfo {
    /// The source file of the hint.
    pub file: String,
    /// 1-based line of the hint.
    pub line: usize,
    /// 1-based column of the hint.
    pub col: usize,
    /// The label to render, for example `: Nat::AsType`.
    pub label: String,
    /// The hint kind: `"type"` or `"parameter"`.
    pub kind: String,
    /// Optional tooltip shown when hovering the hint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
}

/// The goal context around one cursor position.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectGoalResult {
    /// The queried file.
    pub file: String,
    /// The queried 1-based line.
    pub line: usize,
    /// The queried 1-based column.
    pub col: usize,
    /// The enclosing top-level `zfn`, when the cursor is inside one.
    pub enclosing_fn: Option<String>,
    /// The enclosing function's declared return bound.
    pub return_bound: Option<String>,
    /// Ambient parameter bindings.
    pub ambient_bindings: Vec<AmbientBinding>,
    /// The nearest scrutinee domain, when the cursor is inside a `match`.
    pub scrutinee_domain: Option<String>,
    /// Constructors still missing from the nearest `match`.
    pub missing_arms: Vec<String>,
    /// Diagnostics whose span contains the cursor.
    pub diagnostics_at_cursor: Vec<DttDiagnostic>,
    /// Named typed holes declared in the enclosing function, keyed by `hole_name`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub holes: BTreeMap<String, HoleInfoView>,
}

/// One resolved DTT item definition and its original surface source snippet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinitionResult {
    /// Canonical qualified item name (e.g. `Shape`, `Instr::OpCount`, `Todo::inner`).
    pub name: String,
    /// Item kind: `"zenum"`, `"zstruct"`, `"decl_zfn"`, `"zfn"`, or `"hole"`.
    pub kind: String,
    /// Source location covering the full extracted definition snippet.
    pub span: SpanInfo,
    /// Original surface source snippet (including leading doc comments through
    /// the balanced closing `}` or `;`).
    pub source: String,
}

/// Result of speculatively testing (and optionally applying) a fill for a
/// named typed hole (`?name`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillHoleResult {
    /// Qualified hole key (`"{fn_name}::{hole_name}"`).
    pub hole: String,
    /// Replacement expression tested for the hole.
    pub replacement: String,
    /// Source file containing the hole.
    pub file: String,
    /// Exact span of `?name` replaced.
    pub span: SpanInfo,
    /// Whether substituting `replacement` produced zero non-hole errors
    /// (remaining `?name` holes — including newly introduced sub-holes — are allowed).
    pub typechecks: bool,
    /// Whether the entire crate is now completely error-free and hole-free.
    pub crate_ok: bool,
    /// Whether the edit was written to disk (only when `apply == true` and `typechecks == true`).
    pub applied: bool,
    /// Non-hole error diagnostics produced by the speculative fill.
    pub errors: Vec<DttDiagnostic>,
    /// Remaining named typed holes after substituting `replacement`
    /// (including any new sub-holes such as `TNat::Succ<?rest>` with inferred goals).
    pub remaining_holes: BTreeMap<String, HoleInfoView>,
}
