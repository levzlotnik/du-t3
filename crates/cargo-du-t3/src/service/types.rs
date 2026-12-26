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
    /// Paste-ready match-arm skeleton, for example `Succ<N: Nat::Value> => ...`.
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
    /// First attached `decl zfn` signature name, if this function has a
    /// Pi signature attachment.
    pub sig_name: Option<String>,
    /// All `decl zfn` signature names this function is attached to via
    /// `impl zfn Sig { ... } for ...;`.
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

/// Compact count of named typed holes by source file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolesSummary {
    /// Total number of named typed holes.
    pub total: usize,
    /// Hole counts keyed by source file path.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub by_file: BTreeMap<String, usize>,
}

/// The result of checking one crate with all Phase 2A/2B passes and rustc analysis.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    /// Whether the crate passed every DTT, hole, and rustc check.
    pub ok: bool,
    /// Local crate name.
    pub crate_name: String,
    /// Structured diagnostics collected during the pass (non-hole errors first;
    /// `typed_hole` entries are included only when requested).
    pub diagnostics: Vec<DttDiagnostic>,
    /// Total number of non-hole errors before capping at `max_errors`.
    pub total_errors: usize,
    /// Whether `diagnostics` was truncated at `max_errors`.
    pub truncated: bool,
    /// Compact count of named typed holes by file.
    pub holes_summary: HolesSummary,
    /// Rendered rustc error messages when rustc reported errors not already
    /// classified into `diagnostics` (for example plain Rust `E0308`/`E0311`
    /// errors).
    #[serde(default)]
    pub rustc_errors: Vec<String>,
}

/// One compact entry in the paginated typed-hole index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HoleListItem {
    /// Qualified hole key (`"{fn_name}::{hole_name}"`).
    pub key: String,
    /// Source file containing the hole.
    pub file: String,
    /// 1-based line of the hole token.
    pub line: usize,
    /// Joined direct expected obligations of the hole.
    pub expected: String,
    /// Number of in-scope bindings that satisfy the hole's direct goal.
    pub in_scope_count: usize,
}

/// Result of `list_holes`: a compact paginated hole index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListHolesResult {
    /// Total number of holes matching the filters before pagination.
    pub total: usize,
    /// The requested page of compact hole entries.
    pub holes: Vec<HoleListItem>,
}

/// Paste-ready match guidance for one `zenum` binding in a hole's scope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchableBinding {
    /// The in-scope binding name.
    pub name: String,
    /// Fully qualified `zenum` domain name of the binding.
    pub domain: String,
    /// ATB index names of the domain.
    pub indices: Vec<String>,
    /// A skeleton scrutinee type hint.
    pub scrutinee_hint: Option<String>,
    /// Paste-ready arm skeletons.
    pub arms: Vec<String>,
    /// A complete `match` snippet for this binding.
    pub snippet: String,
}

/// Result of `inspect_hole`: a deep-dive view of one named typed hole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectHoleResult {
    /// Qualified hole key (`"{fn_name}::{hole_name}"`).
    pub key: String,
    /// Hole identifier (`name` from `?name`).
    pub name: String,
    /// Enclosing top-level `zfn` path.
    pub owner: String,
    /// Source file containing the hole, when known.
    pub file: Option<String>,
    /// 1-based line of the hole token, when known.
    pub line: Option<usize>,
    /// Structural site and enclosing expression, when resolved.
    pub site: Option<HoleSiteView>,
    /// Local bindings in scope at the hole site.
    pub context: Vec<HoleContextEntry>,
    /// Backwards-inferred direct + indirect trait obligations.
    pub goal: GoalView,
    /// Solver-validated replacement suggestions (functions capped by caller).
    pub suggestions: SuggestionsView,
    /// Paste-ready match-arm snippets for any `zenum` binding in scope.
    #[serde(default)]
    pub matchable_bindings: Vec<MatchableBinding>,
}

/// One hole substitution applied by a batch `fill_holes` call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillHoleEntry {
    /// Qualified hole key (`"{fn_name}::{hole_name}"`).
    pub hole: String,
    /// Replacement expression tested for the hole.
    pub replacement: String,
    /// Source file containing the hole.
    pub file: String,
    /// Exact span of `?name` replaced.
    pub span: SpanInfo,
}

/// Result of speculatively testing (and optionally applying) one or more
/// named typed hole fills in a single compiler pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FillHolesResult {
    /// Whether substituting all fills produced zero non-hole errors.
    pub typechecks: bool,
    /// Whether the entire crate is now completely error-free and hole-free.
    pub crate_ok: bool,
    /// Whether the edits were written to disk (only when `apply == true` and
    /// `typechecks == true`).
    pub applied: bool,
    /// The resolved fills applied in the speculative overlay.
    pub fills: Vec<FillHoleEntry>,
    /// Non-hole error diagnostics produced by the speculative fill.
    pub errors: Vec<DttDiagnostic>,
    /// Keys of named typed holes introduced by the fills (not present in the baseline).
    #[serde(default)]
    pub new_holes: Vec<String>,
    /// Remaining named typed holes in files touched by the fills.
    #[serde(default)]
    pub remaining_holes_in_touched_files: BTreeMap<String, HoleInfoView>,
}

/// Compact counts of a crate's DTT program items.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramCounts {
    /// Number of `zenum` domains.
    pub zenums: usize,
    /// Number of `zstruct` domains.
    pub zstructs: usize,
    /// Number of `decl zfn` signatures.
    pub decl_zfns: usize,
    /// Number of `zfn` functions.
    pub zfns: usize,
    /// Number of named typed holes.
    pub holes: usize,
}

/// Compact counts for one module path group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleCount {
    /// Enclosing module path.
    pub module: String,
    /// Number of `zenum` domains in the module.
    pub zenums: usize,
    /// Number of `zstruct` domains in the module.
    pub zstructs: usize,
    /// Number of `decl zfn` signatures in the module.
    pub decl_zfns: usize,
    /// Number of `zfn` functions in the module.
    pub zfns: usize,
    /// Number of named typed holes owned by items in the module.
    pub holes: usize,
}

/// One compact item in the scoped/grouped program index.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgramItem {
    /// Fully qualified item name.
    pub name: String,
    /// Item kind: `"zenum"`, `"zstruct"`, `"decl_zfn"`, or `"zfn"`.
    pub kind: String,
    /// Enclosing module path.
    pub module: String,
    /// Declared type parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<String>,
    /// Declared return bound, when recoverable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_bound: Option<String>,
    /// Number of named typed holes in this item.
    pub holes: usize,
    /// Surface span, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
}

/// Result of `list_program`: compact counts, module groups, and filtered items.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListProgramResult {
    /// Local crate name.
    pub crate_name: String,
    /// Whole-program item counts.
    pub counts: ProgramCounts,
    /// Per-module item counts (sorted by module path).
    pub modules: Vec<ModuleCount>,
    /// Compact items matching the requested filters.
    pub items: Vec<ProgramItem>,
}

/// One field of a `zenum` constructor with its rendered bound.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CtorFieldDetail {
    /// Field name.
    pub name: String,
    /// Rendered field bound (or `...` when no bound is declared).
    pub bound: String,
}

/// One constructor of a `zenum` with field signatures and arm skeleton.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainCtorDetail {
    /// Constructor name.
    pub name: String,
    /// Constructor fields in declaration order.
    pub fields: Vec<CtorFieldDetail>,
    /// Paste-ready match-arm skeleton.
    pub skeleton: String,
}

/// One record item of a `zstruct` with its bound/default metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainItemDetail {
    /// Item kind: `"type"`, `"const"`, or `"fn"`.
    pub kind: String,
    /// Item name.
    pub name: String,
    /// Rendered trait bound, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound: Option<String>,
    /// Whether the trait supplies a default.
    pub has_default: bool,
    /// Rendered default snippet, when discoverable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// One input argument of a `decl zfn` Pi signature.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiInputDetail {
    /// Argument name.
    pub name: String,
    /// Rendered argument bound, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bound: Option<String>,
}

/// The declared Pi signature of a `decl zfn` domain.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiSignatureDetail {
    /// Type-level signature parameters.
    pub params: Vec<String>,
    /// Caller-supplied input arguments.
    pub inputs: Vec<PiInputDetail>,
    /// Declared return bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_bound: Option<String>,
}

/// One `zfn` defined inside an `impl Dom { ... }` module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainZfnDetail {
    /// Fully qualified function name.
    pub name: String,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Declared parameters.
    pub params: Vec<String>,
    /// Declared return bound, when recoverable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_bound: Option<String>,
    /// Number of remaining named typed holes in this function.
    pub holes: usize,
}

/// One `decl zfn` Pi attachment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentDetail {
    /// Function lambda handle path (`Target__Lambda`).
    pub lambda: String,
    /// Attached target path (`zfn` or constructor lambda handle).
    pub target: String,
    /// Where the attachment was declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
}

/// One fully described local or upstream DTT domain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainDetail {
    /// Fully qualified domain name.
    pub name: String,
    /// Domain kind: `"zenum"`, `"zstruct"`, or `"decl_zfn"`.
    pub kind: String,
    /// Declared type parameters.
    pub params: Vec<String>,
    /// Declared ATB index names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indices: Vec<String>,
    /// `zenum` constructors with field signatures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constructors: Vec<DomainCtorDetail>,
    /// `zstruct` record items with bounds/defaults.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<DomainItemDetail>,
    /// `decl zfn` Pi signature, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pi_signature: Option<PiSignatureDetail>,
    /// `zfn`s defined inside the domain's `impl Dom { ... }` module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zfns: Vec<DomainZfnDetail>,
    /// Attached `macro_rules!` names discoverable on the domain module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<String>,
    /// Ad-hoc Pi attachments targeting a `decl zfn` signature.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<AttachmentDetail>,
    /// Whether a `zstruct` exposes `AsDynTrait`.
    pub has_dyn_trait: bool,
    /// Surface span, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
}

/// Result of `list_domain`.
pub type ListDomainResult = DomainDetail;

/// One parameter of a searchable function/signature entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchParam {
    /// Parameter name.
    pub name: String,
    /// Rendered parameter bound.
    pub bound: String,
}

/// One searchable function, constructor, or Pi signature entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchEntry {
    /// Fully qualified entry name.
    pub name: String,
    /// Entry kind: `"zfn"`, `"ctor"`, or `"decl_zfn"`.
    pub kind: String,
    /// Parameter names and bounds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<SearchParam>,
    /// Return domain name, when the entry returns a DTT domain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_domain: Option<String>,
    /// Rendered return bound, when recoverable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_bound: Option<String>,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Surface span, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanInfo>,
}

/// Result of `find_by_type`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindByTypeResult {
    /// Total number of matches before `limit`.
    pub total: usize,
    /// Matching entries, capped at `limit`.
    pub items: Vec<SearchEntry>,
}

/// The Cargo verification mode for `cargo_verify`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CargoVerifyMode {
    /// Run `cargo check`.
    Check,
    /// Run `cargo test`.
    Test,
    /// Run `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps`.
    Doc,
}

/// The result of one bounded Cargo verification run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CargoVerifyResult {
    /// Whether the command exited 0 without hitting the deadline.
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
    /// An explanatory note when two structurally identical `zstruct` inline
    /// literals still fail `IsDefEq` because of distinct nominal carriers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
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
    /// Enclosing `du_t3::program!` `use` imports visible in the same block.
    #[serde(default)]
    pub imports: Vec<String>,
}


