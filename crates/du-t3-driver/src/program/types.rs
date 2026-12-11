//! Phase 1 data structures: the DTT domains, functions, and impls discovered
//! by [`super::Program::collect`].

#![allow(dead_code)]

use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_middle::ty::{self, GenericArg, Ty};
use rustc_span::{Span, Symbol};

/// Fixed `DefId`s of the `du_t3_core` kernel traits and `Dtt::{MetaKind, ExprKind}` tags.
#[derive(Clone, Debug)]
pub struct KernelDefs {
    /// Crate number of the kernel crate (`du_t3_core`, or the `du_t3` facade
    /// when only the facade is linked).
    pub kernel_crate: CrateNum,
    /// `du_t3_core::Expr` (re-exported as `du_t3::Expr`).
    pub expr_trait: DefId,
    /// `du_t3_core::Expr::__DttExprKind`.
    pub expr_kind_assoc: DefId,
    /// `du_t3_core::Eval` (re-exported as `du_t3::Eval`).
    pub eval_trait: DefId,
    /// `du_t3_core::Eval::__DttEvalOut`.
    pub eval_out_assoc: DefId,
    /// `du_t3_core::IsDefEq` (re-exported as `du_t3::IsDefEq`).
    pub is_def_eq: DefId,
    /// `du_t3_core::Type` (re-exported as `du_t3::Type`).
    pub type_trait: DefId,
    /// `du_t3_core::InferType` (re-exported as `du_t3::InferType`).
    pub infer_type: DefId,
    /// `du_t3_core::TypeCheck` (re-exported as `du_t3::TypeCheck`).
    pub type_check: DefId,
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
    /// `Dtt::ExprKind::Zenum`.
    pub expr_kind_zenum: DefId,
    /// `Dtt::ExprKind::ZenumCtor`.
    pub expr_kind_zenum_ctor: DefId,
    /// `Dtt::ExprKind::Zstruct`.
    pub expr_kind_zstruct: DefId,
    /// `Dtt::ExprKind::ZstructData`.
    pub expr_kind_zstruct_data: DefId,
    /// `Dtt::ExprKind::Pi`.
    pub expr_kind_pi: DefId,
    /// `Dtt::ExprKind::PiLambda`.
    pub expr_kind_pi_lambda: DefId,
    /// `Dtt::ExprKind::Zfn`.
    pub expr_kind_zfn: DefId,
    /// `Dtt::ExprKind::ZfnApp`.
    pub expr_kind_zfn_app: DefId,
    /// `Dtt::ExprKind::PiApp`.
    pub expr_kind_pi_app: DefId,
    /// `Dtt::ExprKind::PiAdapter`.
    pub expr_kind_pi_adapter: DefId,
    /// `Dtt::ExprKind::Motive`.
    pub expr_kind_motive: DefId,
    /// `Dtt::ExprKind::Matcher`.
    pub expr_kind_matcher: DefId,
    /// `Dtt::ExprKind::MatchArm`.
    pub expr_kind_match_arm: DefId,
    /// `Dtt::ExprKind::StructCarrier`.
    pub expr_kind_struct_carrier: DefId,
    /// `Dtt::ExprKind::Block`.
    pub expr_kind_block: DefId,
    /// `Dtt::ExprKind::InternalType`.
    pub expr_kind_internal_type: DefId,
    /// `Dtt::ExprKind::Hole`.
    pub expr_kind_hole: DefId,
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
    /// The 0-generic `Input` telescope trait of the signature.
    pub input_trait: Option<DefId>,
    /// The 0-generic `ReturnCheck` trait of the signature.
    pub return_check: Option<DefId>,
    /// The public `CanCall` trait of the signature.
    pub can_call: Option<DefId>,
    /// `CanCall::Out` associated type.
    pub out_assoc: Option<DefId>,
    /// The higher-order `Call` alias.
    pub call_alias: Option<DefId>,
}

/// Classification of a `ZfnDef`.
#[derive(Clone, Debug)]
pub enum ZfnKind {
    /// Standalone `zfn F`.
    Standalone,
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

/// One lowered compute arm of a local `_match_k` module.
#[derive(Clone, Debug)]
pub struct ArmDef<'tcx> {
    /// Constructor name (the `Matcher` associated-type name).
    pub name: Symbol,
    /// The `Arm{Ctor}` carrier struct `DefId`.
    pub arm_struct: DefId,
    /// Surface span of the arm.
    pub span: Span,
    /// The constructor applied to the arm's pattern parameters, expressed in
    /// the arm `Input` impl's generic parameter space.
    pub scrut_ty: Ty<'tcx>,
    /// `impl Input for Arm{Ctor}<...>`.
    pub input_impl: LocalDefId,
    /// `impl Dtt::Eval for Arm{Ctor}<...>`; `None` for an impossible (`=> !`) arm.
    pub eval_impl: Option<LocalDefId>,
    /// `impl ArmCheck for Arm{Ctor}<...>`; `None` for an impossible arm.
    pub arm_check_impl: Option<LocalDefId>,
    /// Canonical `impl InferType for Arm{Ctor}<...>`.
    pub infer_impl: Option<DefId>,
}

/// A duplicated match arm reported from a repeated `Arm{Ctor}` `Eval` impl.
#[derive(Clone, Debug)]
pub struct DuplicateArm {
    /// Constructor name.
    pub name: Symbol,
    /// Span of the first arm.
    pub first_span: Span,
    /// Span of the repeated arm.
    pub span: Span,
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

/// Discovered standalone `zfn` or local `_match_k` function.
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
    /// Standalone or `_match_k`.
    pub kind: ZfnKind,
    /// Immediate module that emitted this `_match_k` (the `zfn` for a body
    /// match, a `_match_k` for a nested arm match, or a block/literal module).
    pub match_owner: Option<DefId>,
    /// Effective scrutinee slot in the input telescope when this function owns
    /// a match (either its own top-level match or a delegated `_match_k`).
    pub scrut_slot: Option<usize>,
    /// The scrutinee slot recorded in this module's own `__DTT_META` (only a
    /// top-level parameter match or `_match_k` records one).
    pub own_scrut_slot: Option<usize>,
    /// Resolved scrutinee `Domain` module `DefId` when this module owns a match.
    pub scrut_dom: Option<DefId>,
    /// ATB index names explicitly written in `match ... as Dom::AsTrait<..., Idx = ...>`.
    pub match_atbs: Vec<Symbol>,
    /// The local `App<...>` unevaluated application struct (standalone `zfn`).
    pub app_struct: Option<DefId>,
    /// The `Input` telescope trait (on `_match_k`).
    pub input_trait: Option<DefId>,
    /// The body `impl Dtt::Eval for App<...>` (top-level `zfn`) or `None`.
    pub eval_impl: Option<LocalDefId>,
    /// The direct-body `impl _ReturnCheck<...> for App<...>` (direct `zfn`) or `None`.
    pub return_check_impl: Option<LocalDefId>,
    /// The `ArmCheck` trait (on `_match_k`).
    pub arm_check_trait: Option<DefId>,
    /// The public `CanCall` trait.
    pub can_call: Option<DefId>,
    /// `CanCall::Out` associated type `DefId`.
    pub out_assoc: Option<DefId>,
    /// The public `Call` alias.
    pub call_alias: Option<DefId>,
    /// Compute arms (only populated for `_match_k` modules).
    pub arms: Vec<ArmDef<'tcx>>,
    /// Repeated match arms.
    pub duplicate_arms: Vec<DuplicateArm>,
    /// `impl Dom::Matcher for _match_k::Matcher`.
    pub matcher_impl: Option<LocalDefId>,
    /// Descendant `_block_k` modules.
    pub blocks: Vec<ComputeBlockDef<'tcx>>,
    /// Descendant `_struct_k` modules.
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

/// One discovered ad-hoc signature attachment (`impl ... [Handle =] Zfn<...> as Sig<...>(...)`),
/// recovered from `Dtt::ExprKind::PiAdapter<Sig::AsType<...>, Target>`.
#[derive(Clone, Debug)]
pub struct AttachmentDef<'tcx> {
    /// Target `decl zfn` signature module `DefId`.
    pub sig_def: DefId,
    /// Target `zfn` module `DefId` (for `Zfn::AsTerm`) or named handle struct `DefId`.
    pub fn_def: DefId,
    /// Whether `fn_def` is a named attachment handle struct rather than a `zfn` module.
    pub is_named_handle: bool,
    /// The `adapters::pi_<hash>::Adapter` struct `DefId`.
    pub adapter_def: DefId,
    /// The corresponding `impl Sig::Interface for Target` `DefId`, if found.
    pub iface_impl: Option<DefId>,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Surface span of the attachment.
    pub span: Span,
    /// The `Sig::AsType<...>` type argument carried by `PiAdapter`.
    pub sig_ty: Ty<'tcx>,
    /// The `Target` (`Zfn::AsTerm` or named handle) type argument carried by `PiAdapter`.
    pub fn_term_ty: Ty<'tcx>,
}
