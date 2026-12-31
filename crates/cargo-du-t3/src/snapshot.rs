//! Owned, `serde`-serializable snapshots for the analysis stages:
//! - [`MacroIrSnapshot`] (`--stage macro`)
//! - [`ABISnapshot`] (`--stage abi`)
//! - [`DttIRSnapshot`] (`--stage dtt`)
//!
//! None of these types carry `'tcx`, `DefId`, or any other `rustc_private`
//! handle, so they can be serialized directly to JSON files and consumed by
//! external tooling, doc-pane generators, and Lean exporters.

use std::collections::BTreeMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, TyCtxt};
use rustc_span::Span;
use serde::Serialize;

use crate::abi::ABI;
use crate::compat;
use crate::diag;
use crate::holes::HoleSite;
use crate::ir::DttIR;
use crate::program::{
    DomainTypeExpr, ExprKind, HoleEnclosingExpr, MatchOwner, MatchScrut, MatcherLikeExpr,
    MotiveLikeExpr, Program, ZfnBody, ZfnTarget,
};

/// Render a source span as `"file:line:col"` (or `""` if unavailable).
fn fmt_span(tcx: TyCtxt<'_>, span: Span) -> String {
    match diag::span_info(tcx.sess.source_map(), span) {
        Some(s) => format!("{}:{}:{}", s.file, s.line, s.col),
        None => String::new(),
    }
}

/// Format a `ty::AssocKind` tag cleanly.
fn assoc_kind_str(kind: ty::AssocKind) -> &'static str {
    match kind {
        ty::AssocKind::Type { .. } => "type",
        ty::AssocKind::Const { .. } => "const",
        ty::AssocKind::Fn { .. } => "fn",
    }
}

/// One `du_t3::program!` Macro IR payload reflected from `Dtt::MacroIrMeta`.
#[derive(Clone, Debug, Serialize)]
pub struct MacroIrInvocation {
    /// Clean module path of the emitted marker impl.
    pub impl_path: String,
    /// Whether this invocation belongs to the local crate.
    pub is_local: bool,
    /// Source location of the marker impl.
    pub span: String,
    /// Parsed Macro IR JSON tree emitted by `du-t3-macros`.
    pub ir: serde_json::Value,
}

/// Owned snapshot for `--stage macro`.
#[derive(Clone, Debug, Serialize)]
pub struct MacroIrSnapshot {
    /// Collected Macro IR invocations in deterministic path order.
    pub invocations: Vec<MacroIrInvocation>,
}

/// Snapshot of a domain type-former (`zenum`, `zstruct`, or `decl zfn`).
#[derive(Clone, Debug, Serialize)]
pub struct DomainTypeRefSnapshot {
    /// Domain kind (`"zenum"`, `"zstruct"`, or `"pi"`).
    pub kind: &'static str,
    /// Rendered `AsType<...>` type.
    pub ty: String,
    /// Clean path of the `AsType` struct.
    pub def_path: String,
    /// Clean path of the owning domain module.
    pub domain: String,
}

/// Snapshot of a `Dtt::ExprKind` value preserving every relational child.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "variant")]
pub enum ABIExprKindSnapshot {
    Zenum { ty: String, def_path: String, domain: String },
    ZenumCtor { ty: String, def_path: String, of: DomainTypeRefSnapshot },
    Zstruct { ty: String, def_path: String, domain: String },
    ZstructData { ty: String, def_path: String, of: DomainTypeRefSnapshot },
    Pi { ty: String, def_path: String, domain: String },
    PiLambda { ty: String, def_path: String, of: DomainTypeRefSnapshot },
    Zfn { ty: String, def_path: String, target_kind: &'static str, target: String },
    ZfnApp { ty: String, def_path: String, fn_term: String, target: String },
    PiApp { ty: String, def_path: String, sig: DomainTypeRefSnapshot },
    Motive { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    Matcher { ty: String, def_path: String, motive: String, motive_kind: &'static str, domain: String },
    MatchArm { ty: String, def_path: String, matcher: String, matcher_kind: &'static str, motive: String, domain: String },
    StructCarrier { ty: String, def_path: String, of: DomainTypeRefSnapshot },
    Block { ty: String, def_path: String, owner: String },
    Match { ty: String, def_path: String, owner: String },
    PiMotiveStep { ty: String, def_path: String, matcher: String, matcher_kind: &'static str, domain: String },
    PiMotiveLam { ty: String, def_path: String, sig: DomainTypeRefSnapshot, owner: String },
    MatchAsType { ty: String, def_path: String },
    TypeSort { ty: String, def_path: String },
    IndexPlaceholder { ty: String, def_path: String },
    Hole { ty: String, def_path: String, name: String, owner: String, enclosing_kind: &'static str, enclosing: String },
    SortBump { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    SortWrap { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    DefaultMotive { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    BelowLargeMatcher { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    BRecMotive { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    BRecMatcher { ty: String, def_path: String, dom: DomainTypeRefSnapshot },
    BelowMotiveFamily { ty: String, def_path: String, motive: String, domain: String },
    BRecStepImpl { ty: String, def_path: String, motive: String, domain: String },
    BelowPairType { ty: String, def_path: String },
    BelowPair { ty: String, def_path: String },
    BelowEntry { ty: String, def_path: String },
}

impl ABIExprKindSnapshot {
    /// Short variant name for histogram counts.
    fn variant_name(&self) -> &'static str {
        match self {
            ABIExprKindSnapshot::Zenum { .. } => "Zenum",
            ABIExprKindSnapshot::ZenumCtor { .. } => "ZenumCtor",
            ABIExprKindSnapshot::Zstruct { .. } => "Zstruct",
            ABIExprKindSnapshot::ZstructData { .. } => "ZstructData",
            ABIExprKindSnapshot::Pi { .. } => "Pi",
            ABIExprKindSnapshot::PiLambda { .. } => "PiLambda",
            ABIExprKindSnapshot::Zfn { .. } => "Zfn",
            ABIExprKindSnapshot::ZfnApp { .. } => "ZfnApp",
            ABIExprKindSnapshot::PiApp { .. } => "PiApp",
            ABIExprKindSnapshot::Motive { .. } => "Motive",
            ABIExprKindSnapshot::Matcher { .. } => "Matcher",
            ABIExprKindSnapshot::MatchArm { .. } => "MatchArm",
            ABIExprKindSnapshot::StructCarrier { .. } => "StructCarrier",
            ABIExprKindSnapshot::Block { .. } => "Block",
            ABIExprKindSnapshot::Match { .. } => "Match",
            ABIExprKindSnapshot::PiMotiveStep { .. } => "PiMotiveStep",
            ABIExprKindSnapshot::PiMotiveLam { .. } => "PiMotiveLam",
            ABIExprKindSnapshot::MatchAsType { .. } => "MatchAsType",
            ABIExprKindSnapshot::TypeSort { .. } => "TypeSort",
            ABIExprKindSnapshot::IndexPlaceholder { .. } => "IndexPlaceholder",
            ABIExprKindSnapshot::Hole { .. } => "Hole",
            ABIExprKindSnapshot::SortBump { .. } => "SortBump",
            ABIExprKindSnapshot::SortWrap { .. } => "SortWrap",
            ABIExprKindSnapshot::DefaultMotive { .. } => "DefaultMotive",
            ABIExprKindSnapshot::BelowLargeMatcher { .. } => "BelowLargeMatcher",
            ABIExprKindSnapshot::BRecMotive { .. } => "BRecMotive",
            ABIExprKindSnapshot::BRecMatcher { .. } => "BRecMatcher",
            ABIExprKindSnapshot::BelowMotiveFamily { .. } => "BelowMotiveFamily",
            ABIExprKindSnapshot::BRecStepImpl { .. } => "BRecStepImpl",
            ABIExprKindSnapshot::BelowPairType { .. } => "BelowPairType",
            ABIExprKindSnapshot::BelowPair { .. } => "BelowPair",
            ABIExprKindSnapshot::BelowEntry { .. } => "BelowEntry",
        }
    }
}

/// Snapshot a `DomainTypeExpr`.
fn snap_domain_type<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, d: &DomainTypeExpr<'tcx>) -> DomainTypeRefSnapshot {
    match d {
        DomainTypeExpr::Zenum(e) => DomainTypeRefSnapshot {
            kind: "zenum",
            ty: compat::format_dtt_ty(tcx, prog, e.ty),
            def_path: compat::clean_def_path(tcx, e.def_id),
            domain: compat::clean_def_path(tcx, e.mod_id.0),
        },
        DomainTypeExpr::Zstruct(e) => DomainTypeRefSnapshot {
            kind: "zstruct",
            ty: compat::format_dtt_ty(tcx, prog, e.ty),
            def_path: compat::clean_def_path(tcx, e.def_id),
            domain: compat::clean_def_path(tcx, e.mod_id.0),
        },
        DomainTypeExpr::Pi(e) => DomainTypeRefSnapshot {
            kind: "pi",
            ty: compat::format_dtt_ty(tcx, prog, e.ty),
            def_path: compat::clean_def_path(tcx, e.def_id),
            domain: compat::clean_def_path(tcx, e.mod_id.0),
        },
    }
}

/// Snapshot a `MotiveLikeExpr` kind tag.
fn motive_kind_str(m: &MotiveLikeExpr<'_>) -> &'static str {
    match m {
        MotiveLikeExpr::Motive(_) => "motive",
        MotiveLikeExpr::DefaultMotive(_) => "default_motive",
        MotiveLikeExpr::BRecMotive(_) => "brec_motive",
    }
}

/// Snapshot a `MatcherLikeExpr` kind tag.
fn matcher_kind_str(m: &MatcherLikeExpr<'_>) -> &'static str {
    match m {
        MatcherLikeExpr::Matcher(_) => "matcher",
        MatcherLikeExpr::BRecStepImpl(_) => "brec_step_impl",
    }
}

/// Snapshot a `HoleEnclosingExpr` kind tag.
fn enclosing_kind_str(e: &HoleEnclosingExpr<'_>) -> &'static str {
    match e {
        HoleEnclosingExpr::ZfnApp(_) => "zfn_app",
        HoleEnclosingExpr::MatchArm(_) => "match_arm",
        HoleEnclosingExpr::PiMotiveStep(_) => "pi_motive_step",
        HoleEnclosingExpr::Matcher(_) => "matcher",
        HoleEnclosingExpr::BRecStepImpl(_) => "brec_step_impl",
        HoleEnclosingExpr::Block(_) => "block",
        HoleEnclosingExpr::Match(_) => "match",
        HoleEnclosingExpr::StructCarrier(_) => "struct_carrier",
    }
}

/// Snapshot a `ZfnTarget`.
fn snap_zfn_target<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, t: ZfnTarget) -> (&'static str, String) {
    match t {
        ZfnTarget::Standalone(id) => ("standalone", compat::clean_def_path(tcx, prog.zfn_display_def_id(id))),
        ZfnTarget::NamedHandle(d) => ("named_handle", compat::clean_def_path(tcx, d)),
    }
}

/// Snapshot any `ExprKind<'tcx>` losslessly.
fn snap_expr_kind<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, k: &ExprKind<'tcx>) -> ABIExprKindSnapshot {
    let fty = |t| compat::format_dtt_ty(tcx, prog, t);
    let dp = |d| compat::clean_def_path(tcx, d);
    match k {
        ExprKind::Zenum(e) => ABIExprKindSnapshot::Zenum { ty: fty(e.ty), def_path: dp(e.def_id), domain: dp(e.mod_id.0) },
        ExprKind::ZenumCtor(e) => ABIExprKindSnapshot::ZenumCtor {
            ty: fty(e.ty), def_path: dp(e.def_id),
            of: snap_domain_type(tcx, prog, &DomainTypeExpr::Zenum(e.of.clone())),
        },
        ExprKind::Zstruct(e) => ABIExprKindSnapshot::Zstruct { ty: fty(e.ty), def_path: dp(e.def_id), domain: dp(e.mod_id.0) },
        ExprKind::ZstructData(e) => ABIExprKindSnapshot::ZstructData {
            ty: fty(e.ty), def_path: dp(e.def_id),
            of: snap_domain_type(tcx, prog, &DomainTypeExpr::Zstruct(e.of.clone())),
        },
        ExprKind::Pi(e) => ABIExprKindSnapshot::Pi { ty: fty(e.ty), def_path: dp(e.def_id), domain: dp(e.mod_id.0) },
        ExprKind::PiLambda(e) => ABIExprKindSnapshot::PiLambda {
            ty: fty(e.ty), def_path: dp(e.def_id),
            of: snap_domain_type(tcx, prog, &DomainTypeExpr::Pi(e.of.clone())),
        },
        ExprKind::Zfn(e) => {
            let (target_kind, target) = snap_zfn_target(tcx, prog, e.target);
            ABIExprKindSnapshot::Zfn { ty: fty(e.ty), def_path: dp(e.def_id), target_kind, target }
        }
        ExprKind::ZfnApp(e) => {
            let (_, target) = snap_zfn_target(tcx, prog, e.fn_term.target);
            ABIExprKindSnapshot::ZfnApp { ty: fty(e.ty), def_path: dp(e.def_id), fn_term: fty(e.fn_term.ty), target }
        }
        ExprKind::PiApp(e) => ABIExprKindSnapshot::PiApp {
            ty: fty(e.ty), def_path: dp(e.def_id),
            sig: snap_domain_type(tcx, prog, &DomainTypeExpr::Pi(e.sig.clone())),
        },
        ExprKind::Motive(e) => ABIExprKindSnapshot::Motive {
            ty: fty(e.ty), def_path: dp(e.def_id), dom: snap_domain_type(tcx, prog, &e.dom),
        },
        ExprKind::Matcher(e) => ABIExprKindSnapshot::Matcher {
            ty: fty(e.ty), def_path: dp(e.def_id),
            motive: fty(e.motive.ty()), motive_kind: motive_kind_str(&e.motive),
            domain: dp(e.motive.domain_id().def_id()),
        },
        ExprKind::MatchArm(e) => ABIExprKindSnapshot::MatchArm {
            ty: fty(e.ty), def_path: dp(e.def_id),
            matcher: fty(e.matcher.ty()), matcher_kind: matcher_kind_str(&e.matcher),
            motive: dp(e.matcher.motive_def_id()), domain: dp(e.matcher.domain_id().def_id()),
        },
        ExprKind::StructCarrier(e) => ABIExprKindSnapshot::StructCarrier {
            ty: fty(e.ty), def_path: dp(e.def_id),
            of: snap_domain_type(tcx, prog, &DomainTypeExpr::Zstruct(e.of.clone())),
        },
        ExprKind::Block(e) => ABIExprKindSnapshot::Block { ty: fty(e.ty), def_path: dp(e.def_id), owner: fty(e.owner.ty) },
        ExprKind::Match(e) => ABIExprKindSnapshot::Match { ty: fty(e.ty), def_path: dp(e.def_id), owner: fty(e.owner.ty) },
        ExprKind::PiMotiveStep(e) => ABIExprKindSnapshot::PiMotiveStep {
            ty: fty(e.ty), def_path: dp(e.def_id),
            matcher: fty(e.matcher.ty()), matcher_kind: matcher_kind_str(&e.matcher),
            domain: dp(e.matcher.domain_id().def_id()),
        },
        ExprKind::PiMotiveLam(e) => ABIExprKindSnapshot::PiMotiveLam {
            ty: fty(e.ty), def_path: dp(e.def_id),
            sig: snap_domain_type(tcx, prog, &DomainTypeExpr::Pi(e.sig.clone())),
            owner: fty(e.owner.ty),
        },
        ExprKind::MatchAsType(e) => ABIExprKindSnapshot::MatchAsType { ty: fty(e.ty), def_path: dp(e.def_id) },
        ExprKind::TypeSort(e) => ABIExprKindSnapshot::TypeSort { ty: fty(e.ty), def_path: dp(e.def_id) },
        ExprKind::IndexPlaceholder(e) => ABIExprKindSnapshot::IndexPlaceholder { ty: fty(e.ty), def_path: dp(e.def_id) },
        ExprKind::Hole(e) => ABIExprKindSnapshot::Hole {
            ty: fty(e.ty), def_path: dp(e.def_id), name: e.name.to_string(),
            owner: fty(e.owner.ty), enclosing_kind: enclosing_kind_str(&e.enclosing),
            enclosing: fty(e.enclosing.ty()),
        },
        ExprKind::SortBump(e) => ABIExprKindSnapshot::SortBump {
            ty: fty(e.ty), def_path: dp(e.def_id), dom: snap_domain_type(tcx, prog, &e.dom),
        },
        ExprKind::SortWrap(e) => ABIExprKindSnapshot::SortWrap {
            ty: fty(e.ty), def_path: dp(e.def_id), dom: snap_domain_type(tcx, prog, &e.dom),
        },
        ExprKind::DefaultMotive(e) => ABIExprKindSnapshot::DefaultMotive {
            ty: fty(e.ty), def_path: dp(e.def_id), dom: snap_domain_type(tcx, prog, &e.dom),
        },
        ExprKind::BelowLargeMatcher(e) => ABIExprKindSnapshot::BelowLargeMatcher {
            ty: fty(e.ty), def_path: dp(e.def_id),
            dom: snap_domain_type(tcx, prog, &DomainTypeExpr::Zenum(e.dom.clone())),
        },
        ExprKind::BRecMotive(e) => ABIExprKindSnapshot::BRecMotive {
            ty: fty(e.ty), def_path: dp(e.def_id),
            dom: snap_domain_type(tcx, prog, &DomainTypeExpr::Zenum(e.dom.clone())),
        },
        ExprKind::BRecMatcher(e) => ABIExprKindSnapshot::BRecMatcher {
            ty: fty(e.ty), def_path: dp(e.def_id),
            dom: snap_domain_type(tcx, prog, &DomainTypeExpr::Zenum(e.dom.clone())),
        },
        ExprKind::BelowMotiveFamily(e) => ABIExprKindSnapshot::BelowMotiveFamily {
            ty: fty(e.ty), def_path: dp(e.def_id), motive: fty(e.motive.ty), domain: dp(e.motive.dom.domain_id().def_id()),
        },
        ExprKind::BRecStepImpl(e) => ABIExprKindSnapshot::BRecStepImpl {
            ty: fty(e.ty), def_path: dp(e.def_id), motive: fty(e.motive.ty), domain: dp(e.motive.dom.domain_id().def_id()),
        },
        ExprKind::BelowPairType(e) => ABIExprKindSnapshot::BelowPairType { ty: fty(e.ty), def_path: dp(e.def_id) },
        ExprKind::BelowPair(e) => ABIExprKindSnapshot::BelowPair { ty: fty(e.ty), def_path: dp(e.def_id) },
        ExprKind::BelowEntry(e) => ABIExprKindSnapshot::BelowEntry { ty: fty(e.ty), def_path: dp(e.def_id) },
    }
}

/// One classified `impl Dtt::Expr` entry in [`ABISnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ABIExprSnapshot {
    /// Clean path of the `Self` ADT.
    pub path: String,
    /// Clean path of the immediate enclosing module.
    pub mod_path: String,
    /// Whether this ADT belongs to the local crate.
    pub is_local: bool,
    /// Source location of the ADT definition.
    pub span: String,
    /// Full classified `ExprKind` payload with all relational children.
    pub kind: ABIExprKindSnapshot,
}

/// One local `Gate` / `Sealed` impl entry in [`ABISnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ABIGateSnapshot {
    /// Clean path of the domain module.
    pub domain: String,
    /// Clean path of the implemented `Self` type.
    pub self_ty: String,
    /// Source location of the impl.
    pub span: String,
}

/// One `impl InferType` entry in [`ABISnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ABIInferImplSnapshot {
    /// Clean path of the impl.
    pub impl_path: String,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Rendered `Self` type.
    pub self_ty: String,
    /// Rendered associated `type Type = ...`, if resolvable.
    pub target_ty: Option<String>,
    /// Source location of the impl.
    pub span: String,
}

/// One structural ABI error discovered during collection.
#[derive(Clone, Debug, Serialize)]
pub struct ABIAbiErrorSnapshot {
    /// Surface-level `[dtt]` error message.
    pub message: String,
    /// Source location of the offending domain or block.
    pub span: String,
}

/// Owned snapshot for `--stage abi`.
#[derive(Clone, Debug, Serialize)]
pub struct ABISnapshot {
    /// Classified `impl Dtt::Expr` entries.
    pub exprs: Vec<ABIExprSnapshot>,
    /// Local `Gate` / `Sealed` impl entries.
    pub local_gates: Vec<ABIGateSnapshot>,
    /// Collected `InferType` impl entries.
    pub infer_type_impls: Vec<ABIInferImplSnapshot>,
    /// Raw counts by `ExprKind` variant name.
    pub expr_kind_counts: BTreeMap<String, usize>,
    /// Whether `Dtt::MacroIrMeta` was resolved in the kernel crate.
    pub has_macro_ir_meta: bool,
    /// Structural ABI errors discovered during collection.
    pub abi_errors: Vec<ABIAbiErrorSnapshot>,
}

/// One `zenum` constructor entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct CtorSnapshot {
    /// Constructor name.
    pub name: String,
    /// Clean path of the constructor struct.
    pub path: String,
    /// Total generic parameters on the constructor struct.
    pub param_count: usize,
    /// Leading `: Type` domain coordinate parameters.
    pub coord_count: usize,
    /// Optional `InferType` impl path.
    pub infer_impl: Option<String>,
    /// Optional `HasEval` impl path.
    pub normal_form_impl: Option<String>,
    /// Optional `Intro` impl path.
    pub intro_impl: Option<String>,
}

/// One `zenum` entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ZenumSnapshot {
    /// Clean surface path.
    pub path: String,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Source location.
    pub span: String,
    /// Index names for indexed GADTs.
    pub indices: Vec<String>,
    /// Whether `elim::large` traits are present.
    pub has_large_elim: bool,
    /// Whether `below` course-of-values traits are present.
    pub has_below: bool,
    /// Constructors in declaration order.
    pub ctors: Vec<CtorSnapshot>,
}

/// One `zstruct` associated item entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct StructItemSnapshot {
    /// Item name.
    pub name: String,
    /// Item kind (`"type"`, `"const"`, or `"fn"`).
    pub kind: &'static str,
    /// Whether the trait supplies a default body/value.
    pub has_default: bool,
}

/// One `zstruct` entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ZstructSnapshot {
    /// Clean surface path.
    pub path: String,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Source location.
    pub span: String,
    /// Clean path of `intro::Interface`.
    pub iface_path: String,
    /// Clean path of `intro::Data`.
    pub data_path: String,
    /// Whether `AsDynTrait` was emitted.
    pub has_as_dyn_trait: bool,
    /// Nominal field projection struct paths.
    pub field_projections: Vec<String>,
    /// Associated items in declaration order.
    pub items: Vec<StructItemSnapshot>,
}

/// One `decl zfn` Pi signature entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct DeclZfnSnapshot {
    /// Clean surface path.
    pub path: String,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Source location.
    pub span: String,
    /// Clean path of `intro::Interface`.
    pub iface_path: String,
    /// Clean path of `intro::Lambda`.
    pub lambda_path: String,
    /// Optional `App` struct path.
    pub app_path: Option<String>,
    /// Optional `Input` telescope trait path.
    pub input_trait: Option<String>,
    /// Optional `ReturnCheck` trait path.
    pub return_check: Option<String>,
}

/// One standalone `zfn` entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ZfnSnapshot {
    /// Clean surface path.
    pub path: String,
    /// Surface function name.
    pub name: String,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Source location.
    pub span: String,
    /// Body shape (`"direct"` or `"match"`).
    pub body_kind: &'static str,
    /// Top-level `_match_0` path when `body_kind == "match"`.
    pub top_match: Option<String>,
    /// Presence flags for canonical impls.
    pub has_infer_impl: bool,
    pub has_eval_impl: bool,
    pub has_intro_impl: bool,
    pub has_type_impl: bool,
    pub has_return_check: bool,
    /// Owned `_match_k` paths.
    pub matches: Vec<String>,
    /// Owned `_block_k` paths.
    pub blocks: Vec<String>,
    /// Owned `_struct_k` paths.
    pub struct_lits: Vec<String>,
    /// Owned named hole paths.
    pub holes: Vec<String>,
}

/// One match arm entry in [`MatchSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct ArmSnapshot {
    /// Constructor name.
    pub name: String,
    /// Source location.
    pub span: String,
    /// Rendered scrutinee pattern type, if available.
    pub scrut_ty: Option<String>,
    pub has_input_impl: bool,
    pub has_eval_impl: bool,
    pub has_arm_check_impl: bool,
    pub has_large_infer_impl: bool,
    pub has_infer_impl: bool,
    /// Direct large-elimination RHS type, if available.
    pub large_rhs_ty: Option<String>,
}

/// One duplicate match arm diagnostic entry.
#[derive(Clone, Debug, Serialize)]
pub struct DuplicateArmSnapshot {
    /// Constructor name.
    pub name: String,
    /// First arm location.
    pub first_span: String,
    /// Duplicate arm location.
    pub span: String,
}

/// One lowered `_match_k` module entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct MatchSnapshot {
    /// Clean module path.
    pub path: String,
    /// Module name (`_match_0`, ...).
    pub name: String,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Source location.
    pub span: String,
    /// Lowering kind (`"Small"`, `"SmallBelow"`, `"Large"`, `"LargeBelow"`).
    pub kind: String,
    /// Enclosing standalone `zfn` path.
    pub root_fn: String,
    /// Immediate owner kind (`"zfn"`, `"match"`, `"block"`, `"struct_lit"`).
    pub owner_kind: &'static str,
    /// Immediate owner path.
    pub owner_path: String,
    /// Whether this is the top-level parameter match of `root_fn`.
    pub is_top_match: bool,
    /// Scrutinee domain path.
    pub scrut_dom: String,
    /// Scrutinee kind (`"param"` or `"expr"`).
    pub scrut_kind: &'static str,
    /// Scrutinee slot index in `_match_k::Input`.
    pub scrut_slot: usize,
    /// Scrutinee input name.
    pub scrut_name: String,
    /// Rendered scrutinee expression type when `scrut_kind == "expr"`.
    pub scrut_ty: Option<String>,
    /// ATB index names bound on `Motive`.
    pub match_atbs: Vec<String>,
    /// Arms in declaration order.
    pub arms: Vec<ArmSnapshot>,
    /// Duplicate arms, if any.
    pub duplicate_arms: Vec<DuplicateArmSnapshot>,
}

/// One lowered `_block_k` compute-block entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct BlockSnapshot {
    /// Clean module path.
    pub path: String,
    /// Enclosing standalone `zfn` path.
    pub owner_fn: String,
    /// Source location.
    pub span: String,
    /// Rendered non-lifetime carrier generic arguments.
    pub carrier_args: Vec<String>,
    /// Ordered `let` binding names.
    pub let_names: Vec<String>,
    /// Whether a `_Let_d` capture supertrait is present.
    pub has_capture_trait: bool,
}

/// One lowered `_struct_k` struct-literal entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct StructLitSnapshot {
    /// Clean module path.
    pub path: String,
    /// Enclosing standalone `zfn` path.
    pub owner_fn: String,
    /// Source location.
    pub span: String,
    /// Target `zstruct` domain path.
    pub target_dom: String,
    /// Rendered `Dom::Interface<...>` trait ref.
    pub iface_trait: String,
    /// Rendered non-lifetime carrier generic arguments.
    pub carrier_args: Vec<String>,
}

/// One Pi attachment entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct AttachmentSnapshot {
    /// Clean impl path.
    pub path: String,
    /// Target `decl zfn` signature path.
    pub sig: String,
    /// Attached target kind (`"standalone"` or `"named_handle"`).
    pub target_kind: &'static str,
    /// Attached target path.
    pub target: String,
    /// Lambda struct path.
    pub lambda: String,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Source location.
    pub span: String,
    /// Rendered `fn_term_ty`.
    pub fn_term_ty: String,
}

/// One named typed hole (`?name`) entry in [`DttIRSnapshot`].
#[derive(Clone, Debug, Serialize)]
pub struct HoleSnapshot {
    /// Qualified hole key (`"{fn}::{name}"`).
    pub key: String,
    /// Surface hole name.
    pub name: String,
    /// Enclosing standalone `zfn` path.
    pub owner_fn: String,
    /// Source file path.
    pub file: String,
    /// 1-based line number.
    pub line: usize,
    /// Structural site kind, if resolved.
    pub site_kind: Option<&'static str>,
}

/// Owned lossless snapshot for `--stage dtt`.
#[derive(Clone, Debug, Serialize)]
pub struct DttIRSnapshot {
    /// Collected `zenum` domains.
    pub zenums: Vec<ZenumSnapshot>,
    /// Collected `zstruct` domains.
    pub zstructs: Vec<ZstructSnapshot>,
    /// Collected `decl zfn` Pi signatures.
    pub decl_zfns: Vec<DeclZfnSnapshot>,
    /// Collected standalone `zfn` functions.
    pub zfns: Vec<ZfnSnapshot>,
    /// Collected `_match_k` lowered match modules.
    pub matches: Vec<MatchSnapshot>,
    /// Collected `_block_k` compute-block modules.
    pub blocks: Vec<BlockSnapshot>,
    /// Collected `_struct_k` struct-literal modules.
    pub struct_lits: Vec<StructLitSnapshot>,
    /// Collected Pi signature attachments.
    pub attachments: Vec<AttachmentSnapshot>,
    /// Collected named typed holes.
    pub holes: Vec<HoleSnapshot>,
}

/// Optional `DefId` -> clean path helper.
fn opt_dp(tcx: TyCtxt<'_>, id: Option<DefId>) -> Option<String> {
    id.map(|d| compat::clean_def_path(tcx, d))
}

/// Build a lossless [`ABISnapshot`] from [`ABI<'_, '_>`].
pub fn build_abi_snapshot<'a, 'tcx>(abi: &ABI<'a, 'tcx>, include_deps: bool) -> ABISnapshot {
    let tcx = abi.tcx();
    let prog = abi.program();
    let mut exprs = Vec::new();
    let mut expr_kind_counts: BTreeMap<String, usize> = BTreeMap::new();
    for (did, entry) in abi.all_exprs() {
        if !include_deps && !did.is_local() {
            continue;
        }
        let kind = snap_expr_kind(tcx, prog, &entry.kind);
        *expr_kind_counts
            .entry(kind.variant_name().to_string())
            .or_insert(0) += 1;
        exprs.push(ABIExprSnapshot {
            path: compat::clean_def_path(tcx, did),
            mod_path: compat::clean_def_path(tcx, entry.mod_id),
            is_local: did.is_local(),
            span: fmt_span(tcx, entry.span),
            kind,
        });
    }
    exprs.sort_by(|a, b| a.path.cmp(&b.path));

    let mut local_gates: Vec<ABIGateSnapshot> = abi
        .local_gate_impls()
        .iter()
        .map(|g| ABIGateSnapshot {
            domain: compat::clean_def_path(tcx, g.dom_id.def_id()),
            self_ty: compat::format_dtt_ty(tcx, prog, g.self_ty),
            span: fmt_span(tcx, g.span),
        })
        .collect();
    local_gates.sort_by(|a, b| a.domain.cmp(&b.domain).then(a.self_ty.cmp(&b.self_ty)));

    let mut infer_type_impls: Vec<ABIInferImplSnapshot> = abi
        .infer_type_impls()
        .iter()
        .filter(|i| include_deps || i.is_local)
        .map(|i| ABIInferImplSnapshot {
            impl_path: compat::clean_def_path(tcx, i.impl_def_id),
            is_local: i.is_local,
            self_ty: compat::format_dtt_ty(tcx, prog, i.self_ty),
            target_ty: i.target_ty.map(|t| compat::format_dtt_ty(tcx, prog, t)),
            span: fmt_span(tcx, i.span),
        })
        .collect();
    infer_type_impls.sort_by(|a, b| a.impl_path.cmp(&b.impl_path));

    let abi_errors = abi
        .abi_errors()
        .iter()
        .map(|e| ABIAbiErrorSnapshot {
            message: e.message.clone(),
            span: fmt_span(tcx, e.span),
        })
        .collect();

    ABISnapshot {
        exprs,
        local_gates,
        infer_type_impls,
        expr_kind_counts,
        has_macro_ir_meta: abi.kernel().macro_ir_meta.is_some(),
        abi_errors,
    }
}

/// Build a lossless [`DttIRSnapshot`] from [`DttIR<'_, '_>`].
pub fn build_driver_snapshot<'a, 'tcx>(
    ir: &DttIR<'a, 'tcx>,
    item_filter: Option<&str>,
    include_deps: bool,
) -> DttIRSnapshot {
    let tcx = ir.tcx();
    let prog = ir.program();
    let matches_filter = |path: &str| match item_filter {
        Some(f) => path == f || path.ends_with(&format!("::{f}")),
        None => true,
    };

    let mut zenums: Vec<ZenumSnapshot> = prog
        .zenums
        .values()
        .filter(|z| include_deps || z.is_local)
        .map(|z| ZenumSnapshot {
            path: compat::clean_def_path(tcx, z.id.0),
            is_local: z.is_local,
            span: fmt_span(tcx, z.span),
            indices: z.indices.iter().map(ToString::to_string).collect(),
            has_large_elim: z.large_elim_trait.is_some(),
            has_below: z.below_brec_matcher.is_some(),
            ctors: z
                .ctors
                .iter()
                .map(|c| CtorSnapshot {
                    name: c.name.to_string(),
                    path: compat::clean_def_path(tcx, c.def_id),
                    param_count: c.param_count,
                    coord_count: c.coord_count,
                    infer_impl: opt_dp(tcx, c.infer_impl),
                    normal_form_impl: opt_dp(tcx, c.normal_form_impl),
                    intro_impl: opt_dp(tcx, c.intro_impl),
                })
                .collect(),
        })
        .filter(|z| matches_filter(&z.path))
        .collect();
    zenums.sort_by(|a, b| a.path.cmp(&b.path));

    let mut zstructs: Vec<ZstructSnapshot> = prog
        .zstructs
        .values()
        .filter(|s| include_deps || s.is_local)
        .map(|s| ZstructSnapshot {
            path: compat::clean_def_path(tcx, s.id.0),
            is_local: s.is_local,
            span: fmt_span(tcx, s.span),
            iface_path: compat::clean_def_path(tcx, s.iface),
            data_path: compat::clean_def_path(tcx, s.data),
            has_as_dyn_trait: s.as_dyn_trait.is_some(),
            field_projections: s
                .field_projections
                .iter()
                .map(|&d| compat::clean_def_path(tcx, d))
                .collect(),
            items: s
                .items
                .iter()
                .map(|i| StructItemSnapshot {
                    name: i.name.to_string(),
                    kind: assoc_kind_str(i.kind),
                    has_default: i.has_default,
                })
                .collect(),
        })
        .filter(|s| matches_filter(&s.path))
        .collect();
    zstructs.sort_by(|a, b| a.path.cmp(&b.path));

    let mut decl_zfns: Vec<DeclZfnSnapshot> = prog
        .decl_zfns
        .values()
        .filter(|d| include_deps || d.is_local)
        .map(|d| DeclZfnSnapshot {
            path: compat::clean_def_path(tcx, d.id.0),
            is_local: d.is_local,
            span: fmt_span(tcx, d.span),
            iface_path: compat::clean_def_path(tcx, d.iface),
            lambda_path: compat::clean_def_path(tcx, d.lambda),
            app_path: opt_dp(tcx, d.app_struct),
            input_trait: opt_dp(tcx, d.input_trait),
            return_check: opt_dp(tcx, d.return_check),
        })
        .filter(|d| matches_filter(&d.path))
        .collect();
    decl_zfns.sort_by(|a, b| a.path.cmp(&b.path));

    let mut zfns: Vec<ZfnSnapshot> = prog
        .zfns
        .values()
        .filter(|z| include_deps || z.is_local)
        .map(|z| {
            let (body_kind, top_match, has_eval_impl) = match z.body {
                ZfnBody::Direct { eval_impl, .. } => ("direct", None, eval_impl.is_some()),
                ZfnBody::Match { eval_impl, match_id } => (
                    "match",
                    Some(compat::clean_def_path(tcx, match_id.0)),
                    eval_impl.is_some(),
                ),
            };
            ZfnSnapshot {
                path: compat::clean_def_path(tcx, prog.zfn_display_def_id(z.id)),
                name: z.name.to_string(),
                is_local: z.is_local,
                span: fmt_span(tcx, z.span),
                body_kind,
                top_match,
                has_infer_impl: z.infer_impl.is_some(),
                has_eval_impl: has_eval_impl || z.normal_form_impl.is_some(),
                has_intro_impl: z.intro_impl.is_some(),
                has_type_impl: z.type_impl.is_some(),
                has_return_check: z.return_check_trait.is_some(),
                matches: z.matches.iter().map(|m| compat::clean_def_path(tcx, m.0)).collect(),
                blocks: z.blocks.iter().map(|b| compat::clean_def_path(tcx, b.0)).collect(),
                struct_lits: z.struct_lits.iter().map(|s| compat::clean_def_path(tcx, s.0)).collect(),
                holes: z.holes.iter().map(|h| compat::clean_def_path(tcx, h.0)).collect(),
            }
        })
        .filter(|z| matches_filter(&z.path))
        .collect();
    zfns.sort_by(|a, b| a.path.cmp(&b.path));

    let mut matches: Vec<MatchSnapshot> = prog
        .matches
        .values()
        .filter(|m| include_deps || m.is_local)
        .map(|m| {
            let (owner_kind, owner_path) = match m.owner {
                MatchOwner::Zfn(id) => ("zfn", compat::clean_def_path(tcx, prog.zfn_display_def_id(id))),
                MatchOwner::Match(id) => ("match", compat::clean_def_path(tcx, id.0)),
                MatchOwner::Block(id) => ("block", compat::clean_def_path(tcx, id.0)),
                MatchOwner::StructLit(id) => ("struct_lit", compat::clean_def_path(tcx, id.0)),
            };
            let (scrut_kind, scrut_slot, scrut_name, scrut_ty) = match m.scrut {
                MatchScrut::Param { slot, name } => ("param", slot, name.to_string(), None),
                MatchScrut::Expr { slot, scrut_ty } => (
                    "expr",
                    slot,
                    "__Scrut".to_string(),
                    scrut_ty.map(|t| compat::format_dtt_ty(tcx, prog, t)),
                ),
            };
            MatchSnapshot {
                path: compat::clean_def_path(tcx, m.id.0),
                name: m.name.to_string(),
                is_local: m.is_local,
                span: fmt_span(tcx, m.span),
                kind: format!("{:?}", m.kind),
                root_fn: compat::clean_def_path(tcx, prog.zfn_display_def_id(m.root_fn)),
                owner_kind,
                owner_path,
                is_top_match: m.is_top_match,
                scrut_dom: compat::clean_def_path(tcx, m.scrut_dom.def_id()),
                scrut_kind,
                scrut_slot,
                scrut_name,
                scrut_ty,
                match_atbs: m.match_atbs.iter().map(ToString::to_string).collect(),
                arms: m
                    .arms
                    .iter()
                    .map(|a| ArmSnapshot {
                        name: a.name.to_string(),
                        span: fmt_span(tcx, a.span),
                        scrut_ty: a.scrut_ty.map(|t| compat::format_dtt_ty(tcx, prog, t)),
                        has_input_impl: a.input_impl.is_some(),
                        has_eval_impl: a.eval_impl.is_some(),
                        has_arm_check_impl: a.arm_check_impl.is_some(),
                        has_large_infer_impl: a.large_infer_impl.is_some(),
                        has_infer_impl: a.infer_impl.is_some(),
                        large_rhs_ty: a.large_rhs_ty.map(|t| compat::format_dtt_ty(tcx, prog, t)),
                    })
                    .collect(),
                duplicate_arms: m
                    .duplicate_arms
                    .iter()
                    .map(|d| DuplicateArmSnapshot {
                        name: d.name.to_string(),
                        first_span: fmt_span(tcx, d.first_span),
                        span: fmt_span(tcx, d.span),
                    })
                    .collect(),
            }
        })
        .filter(|m| matches_filter(&m.root_fn) || matches_filter(&m.path))
        .collect();
    matches.sort_by(|a, b| a.path.cmp(&b.path));

    let mut blocks: Vec<BlockSnapshot> = prog
        .blocks
        .values()
        .filter(|b| include_deps || b.id.0.is_local())
        .map(|b| BlockSnapshot {
            path: compat::clean_def_path(tcx, b.id.0),
            owner_fn: compat::clean_def_path(tcx, prog.zfn_display_def_id(b.owner_fn)),
            span: fmt_span(tcx, b.span),
            carrier_args: b
                .carrier_args
                .iter()
                .map(|a| format!("{a}"))
                .collect(),
            let_names: b.let_names.iter().map(ToString::to_string).collect(),
            has_capture_trait: b.capture_trait.is_some(),
        })
        .filter(|b| matches_filter(&b.owner_fn) || matches_filter(&b.path))
        .collect();
    blocks.sort_by(|a, b| a.path.cmp(&b.path));

    let mut struct_lits: Vec<StructLitSnapshot> = prog
        .struct_lits
        .values()
        .filter(|s| include_deps || s.id.0.is_local())
        .map(|s| StructLitSnapshot {
            path: compat::clean_def_path(tcx, s.id.0),
            owner_fn: compat::clean_def_path(tcx, prog.zfn_display_def_id(s.owner_fn)),
            span: fmt_span(tcx, s.span),
            target_dom: compat::clean_def_path(tcx, s.target_dom.0),
            iface_trait: format!("{}", s.iface_trait_ref),
            carrier_args: s
                .carrier_args
                .iter()
                .map(|a| format!("{a}"))
                .collect(),
        })
        .filter(|s| matches_filter(&s.owner_fn) || matches_filter(&s.path))
        .collect();
    struct_lits.sort_by(|a, b| a.path.cmp(&b.path));

    let mut attachments: Vec<AttachmentSnapshot> = prog
        .attachments
        .values()
        .filter(|a| include_deps || a.is_local)
        .map(|a| {
            let (target_kind, target) = snap_zfn_target(tcx, prog, a.target);
            AttachmentSnapshot {
                path: compat::clean_def_path(tcx, a.iface_impl),
                sig: compat::clean_def_path(tcx, a.sig_id.0),
                target_kind,
                target,
                lambda: compat::clean_def_path(tcx, a.lambda_def),
                is_local: a.is_local,
                span: fmt_span(tcx, a.span),
                fn_term_ty: compat::format_dtt_ty(tcx, prog, a.fn_term_ty),
            }
        })
        .filter(|a| matches_filter(&a.sig) || matches_filter(&a.target))
        .collect();
    attachments.sort_by(|a, b| a.path.cmp(&b.path));

    let mut holes: Vec<HoleSnapshot> = prog
        .holes
        .values()
        .filter(|h| include_deps || h.is_local)
        .map(|h| {
            let owner_fn = compat::clean_def_path(tcx, prog.zfn_display_def_id(h.owner_fn));
            let name = h.name.to_string();
            let span = diag::span_info(tcx.sess.source_map(), h.span);
            let site_kind = h.site.as_ref().map(|s| match s {
                HoleSite::ZfnBody { .. } => "zfn_body",
                HoleSite::MatchArm { .. } => "match_arm",
                HoleSite::MatchScrutinee { .. } => "match_scrutinee",
                HoleSite::LetRhs { .. } => "let_rhs",
                HoleSite::BlockTail { .. } => "block_tail",
                HoleSite::StructField { .. } => "struct_field",
                HoleSite::StructTypeArg { .. } => "struct_type_arg",
            });
            HoleSnapshot {
                key: format!("{owner_fn}::{name}"),
                name,
                owner_fn,
                file: span.as_ref().map(|s| s.file.clone()).unwrap_or_default(),
                line: span.as_ref().map(|s| s.line).unwrap_or(0),
                site_kind,
            }
        })
        .filter(|h| matches_filter(&h.key))
        .collect();
    holes.sort_by(|a, b| a.key.cmp(&b.key));

    DttIRSnapshot {
        zenums,
        zstructs,
        decl_zfns,
        zfns,
        matches,
        blocks,
        struct_lits,
        attachments,
        holes,
    }
}
