//! Phase 1 data structures: the DTT domains, functions, and impls discovered
//! by [`super::Program::collect`].

#![allow(dead_code)]

use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_middle::ty::{self, GenericArg, Ty};
use rustc_span::{Span, Symbol};

/// Fixed `DefId`s of the `du_t3_core` kernel traits and `Dtt::MetaKind` tags.
#[derive(Clone, Debug)]
pub struct KernelDefs {
    /// Crate number of the kernel crate (`du_t3_core`, or the `du_t3` facade
    /// when only the facade is linked).
    pub kernel_crate: CrateNum,
    /// `du_t3_core::Type` (re-exported as `du_t3::Type`).
    pub type_trait: DefId,
    /// `du_t3_core::InferType` (re-exported as `du_t3::InferType`).
    pub infer_type: DefId,
    /// `du_t3_core::TypeCheck` (re-exported as `du_t3::TypeCheck`).
    pub type_check: DefId,
    /// `du_t3_core::AssertEq` (re-exported as `du_t3::AssertEq`).
    pub assert_eq: DefId,
    /// `Dtt::IsDtt`.
    pub is_dtt: DefId,
    /// `Dtt::IsDttTerm`.
    pub is_dtt_term: DefId,
    /// `Dtt::MetaKind::Zenum`.
    pub kind_zenum: DefId,
    /// `Dtt::MetaKind::Zstruct`.
    pub kind_zstruct: DefId,
    /// `Dtt::MetaKind::DeclZfn`.
    pub kind_decl_zfn: DefId,
    /// `Dtt::MetaKind::Zfn`.
    pub kind_zfn: DefId,
}

/// Discovered DTT domain (`zenum`, `zstruct`, or `decl zfn`), local or upstream.
#[derive(Clone, Debug)]
pub enum Domain {
    /// An inductive `zenum` domain.
    Zenum(ZenumDef),
    /// A record `zstruct` domain.
    Zstruct(ZstructDef),
    /// A first-class `decl zfn` function-signature domain.
    DeclZfn(DeclZfnDef),
}

impl Domain {
    /// Domain module `DefId`.
    pub fn mod_id(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.mod_id,
            Domain::Zstruct(s) => s.mod_id,
            Domain::DeclZfn(d) => d.mod_id,
        }
    }

    /// Domain `AsType` struct `DefId`.
    pub fn as_type(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.as_type,
            Domain::Zstruct(s) => s.as_type,
            Domain::DeclZfn(d) => d.as_type,
        }
    }

    /// Domain `AsTrait` trait `DefId`.
    pub fn as_trait(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.as_trait,
            Domain::Zstruct(s) => s.as_trait,
            Domain::DeclZfn(d) => d.as_trait,
        }
    }

    /// Canonical `intro` module `DefId`.
    pub fn intro_mod(&self) -> DefId {
        match self {
            Domain::Zenum(z) => z.intro_mod,
            Domain::Zstruct(s) => s.intro_mod,
            Domain::DeclZfn(d) => d.intro_mod,
        }
    }

    /// Canonical introduction struct `DefId`s allowed to inhabit this domain.
    pub fn canonical_intros(&self) -> Vec<DefId> {
        match self {
            Domain::Zenum(z) => z.ctors.iter().map(|c| c.def_id).collect(),
            Domain::Zstruct(s) => vec![s.data],
            Domain::DeclZfn(d) => vec![d.lambda],
        }
    }
}

/// One constructor of a `zenum` domain.
#[derive(Clone, Debug)]
pub struct CtorDef {
    /// Constructor name.
    pub name: Symbol,
    /// Constructor struct `DefId` inside `{Dom}::intro`.
    pub def_id: DefId,
    /// Canonical `impl InferType for Ctor<...>` `DefId` carrying the
    /// constructor's declared parameter bounds.
    pub infer_impl: Option<DefId>,
    /// Total number of generic parameters on the constructor struct.
    pub param_count: usize,
    /// Number of leading `: Type` domain coordinate parameters.
    pub coord_count: usize,
}

/// Discovered `zenum` domain.
#[derive(Clone, Debug)]
pub struct ZenumDef {
    /// Domain module `DefId`.
    pub mod_id: DefId,
    /// Surface span of the domain.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `formation::AsType`.
    pub as_type: DefId,
    /// `AsTrait`.
    pub as_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// Declared ATB index names from `HasElim` (empty for non-indexed `zenum`s).
    pub indices: Vec<Symbol>,
    /// Constructors in declaration order.
    pub ctors: Vec<CtorDef>,
}

/// One item declared on a `zstruct`'s `Interface` trait.
#[derive(Clone, Debug)]
pub struct StructItemDef {
    /// Item name.
    pub name: Symbol,
    /// Associated item `DefId` on `Interface`.
    pub def_id: DefId,
    /// Associated item kind (`Type`, `Const`, `Fn`).
    pub kind: ty::AssocKind,
    /// Whether the trait supplies a default body / value for the item, so an
    /// impl or struct literal may inherit it.
    pub has_default: bool,
}

/// Discovered `zstruct` domain.
#[derive(Clone, Debug)]
pub struct ZstructDef {
    /// Domain module `DefId`.
    pub mod_id: DefId,
    /// Surface span of the domain.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `formation::AsType`.
    pub as_type: DefId,
    /// `AsTrait`.
    pub as_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Data`.
    pub data: DefId,
    /// Canonical `impl InferType for Data<...>` carrying `Data`'s bounds.
    pub data_infer_impl: Option<DefId>,
    /// Declared record items (`type`, `const`, `fn`).
    pub items: Vec<StructItemDef>,
}

/// Discovered `decl zfn` function-signature domain.
#[derive(Clone, Debug)]
pub struct DeclZfnDef {
    /// Domain module `DefId`.
    pub mod_id: DefId,
    /// Surface span of the domain.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `formation::AsType`.
    pub as_type: DefId,
    /// `AsTrait`.
    pub as_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Lambda`.
    pub lambda: DefId,
    /// `Eval` trait.
    pub eval_trait: Option<DefId>,
    /// `Eval::Out` associated type.
    pub out_assoc: Option<DefId>,
}

/// Classification of a `ZfnDef`.
#[derive(Clone, Debug)]
pub enum ZfnKind {
    /// Standalone `zfn F`.
    Standalone,
    /// `zfn as Sig F`, linked to its `DeclZfn` module `DefId` when resolved.
    ImplOf { sig_mod: Option<DefId> },
    /// Lowered child `_match_k` module.
    NestedMatch {
        /// Enclosing function or `_match_j` module.
        parent: DefId,
        /// `true` when lowered from an expression scrutinee (not a bare var).
        is_expr_scrut: bool,
        /// Surface scrutinee text recorded in `__DTT_META`.
        scrut_text: String,
    },
}

/// One lowered `Eval` clause impl of a local `ZfnDef`.
#[derive(Clone, Debug)]
pub struct ClauseDef<'tcx> {
    /// `LocalDefId` of the `impl ... Eval<...> for Body` item.
    pub impl_def_id: LocalDefId,
    /// Surface span of the arm (or body for a direct clause).
    pub span: Span,
    /// Generic args of `Eval<A_0, ..., A_{n-1}>` matched by this clause (excluding `Self`).
    pub eval_args: &'tcx [GenericArg<'tcx>],
    /// `type Out = Rhs;` type and surface span, when present.
    pub out: Option<(Ty<'tcx>, Span)>,
}

/// One lowered `_block_k` compute block inside a local `ZfnDef`.
#[derive(Clone, Debug)]
pub struct ComputeBlockDef<'tcx> {
    /// `_block_k` module `LocalDefId`.
    pub mod_id: LocalDefId,
    /// Enclosing function module `DefId`.
    pub parent_fn: DefId,
    /// Surface span of the compute block.
    pub span: Span,
    /// `ComputeBlock` trait `DefId`.
    pub compute_trait: DefId,
    /// `impl ComputeBlock for LocalCapture<...>` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Generic args of `LocalCapture<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
    /// Ordered `let` binding names (from `__DTT_META`).
    pub let_names: Vec<Symbol>,
}

/// One lowered `_struct_k` struct literal inside a local `ZfnDef`.
#[derive(Clone, Debug)]
pub struct StructLitDef<'tcx> {
    /// `_struct_k` module `LocalDefId`.
    pub mod_id: LocalDefId,
    /// Enclosing function module `DefId`.
    pub parent_fn: DefId,
    /// Surface span of the struct literal.
    pub span: Span,
    /// Resolved target `Zstruct` domain module `DefId`.
    pub target_dom: Option<DefId>,
    /// Instantiated `Dom::Interface<TArgs...>` trait ref on `Carrier`.
    pub iface_trait_ref: ty::TraitRef<'tcx>,
    /// `impl Interface for Carrier<...>` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Generic args of `Carrier<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
}

/// Discovered `zfn`, `zfn as Sig`, or local `_match_k` function.
#[derive(Clone, Debug)]
pub struct ZfnDef<'tcx> {
    /// Function module `DefId`.
    pub mod_id: DefId,
    /// Function name.
    pub name: Symbol,
    /// Surface span of the function (or `match` keyword for `_match_k`).
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Standalone, `zfn as Sig`, or `_match_k`.
    pub kind: ZfnKind,
    /// Index of the scrutinee slot in `Eval<...>` when this module owns a match.
    pub scrut_slot: Option<usize>,
    /// Resolved scrutinee `Domain` module `DefId` when this module owns a match.
    pub scrut_dom: Option<DefId>,
    /// ATB index names explicitly written in `match ... as Dom::AsTrait<..., Idx = ...>`.
    pub match_atbs: Vec<Symbol>,
    /// `Body` marker struct `DefId`.
    pub body_struct: Option<DefId>,
    /// `Eval` trait `DefId` (`Sig::Eval` for `zfn as Sig`, or local `Eval`).
    pub eval_trait: Option<DefId>,
    /// `Eval::Out` associated type `DefId`.
    pub out_assoc: Option<DefId>,
    /// Local `Eval` clause impls (empty for upstream functions).
    pub clauses: Vec<ClauseDef<'tcx>>,
    /// Direct child `_block_k` modules.
    pub blocks: Vec<ComputeBlockDef<'tcx>>,
    /// Direct child `_struct_k` modules.
    pub struct_lits: Vec<StructLitDef<'tcx>>,
    /// Direct child `_match_k` module `DefId`s (also entered in `Program::functions`).
    pub child_matches: Vec<DefId>,
}

/// One `impl InferType` across the crate graph.
#[derive(Clone, Debug)]
pub struct InferImpl<'tcx> {
    /// Impl `DefId`.
    pub impl_def_id: DefId,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// `Self` type of the impl.
    pub self_ty: Ty<'tcx>,
    /// Associated `type Type = ...` value, if resolvable.
    pub target_ty: Option<Ty<'tcx>>,
    /// Span of the impl.
    pub span: Span,
}

/// One local `impl` of a DTT domain's `Gate` or `seal::Sealed`.
#[derive(Clone, Debug)]
pub struct GateImpl<'tcx> {
    /// Local impl `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Target domain module `DefId`.
    pub dom_id: DefId,
    /// `Self` type of the impl.
    pub self_ty: Ty<'tcx>,
    /// Span of the impl.
    pub span: Span,
}
