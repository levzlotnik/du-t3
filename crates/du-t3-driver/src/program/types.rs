//! Phase 1 entity definitions for [`super::Program`]: kernel defs, classified
//! expressions, domains (`ZenumDef`, `ZstructDef`, `DeclZfnDef`), standalone
//! `ZfnDef`, separate `MatchDef`, `BlockDef`, `StructLitDef`, `AttachmentDef`,
//! `HoleDef`, and closed-world impl tables.

#![allow(dead_code)]

use rustc_hir::def_id::{CrateNum, DefId, LocalDefId};
use rustc_middle::ty::{self, GenericArg, Ty};
use rustc_span::{Span, Symbol};

use super::expr_kind::ExprKind;
use super::ids::{
    AttachmentId, BlockId, DeclZfnId, DomainId, HoleId, MatchId, MatchOwner, MatchScrut,
    StructLitId, ZenumId, ZfnBody, ZfnId, ZfnTarget, ZstructId,
};

/// Fixed `DefId`s of the `du_t3_core` kernel traits, 10 global marker
/// supertraits, and 17 `Dtt::ExprKind` tags.
#[derive(Clone, Debug)]
pub struct KernelDefs {
    /// Crate number of the kernel crate (`du_t3_core`).
    pub kernel_crate: CrateNum,
    /// `du_t3_core::Expr`.
    pub expr_trait: DefId,
    /// `du_t3_core::Expr::__DttExprKind`.
    pub expr_kind_assoc: DefId,
    /// `du_t3_core::Eval`.
    pub eval_trait: DefId,
    /// `du_t3_core::Eval::__DttEvalOut`.
    pub eval_out_assoc: DefId,
    /// `du_t3_core::IsDefEq`.
    pub is_def_eq: DefId,
    /// `du_t3_core::Type`.
    pub type_trait: DefId,
    /// `du_t3_core::InferType`.
    pub infer_type: DefId,
    /// `du_t3_core::InferType::Type`.
    pub infer_type_assoc: DefId,
    /// `du_t3_core::TypeCheck`.
    pub type_check: DefId,
    /// `du_t3_core::Dtt::AsTrait`.
    pub dtt_as_trait: DefId,
    /// `du_t3_core::Dtt::Motive`.
    pub dtt_motive: DefId,
    /// `du_t3_core::Dtt::Matcher`.
    pub dtt_matcher: DefId,
    /// `du_t3_core::Dtt::HasElim`.
    pub dtt_has_elim: DefId,
    /// `du_t3_core::Dtt::Interface`.
    pub dtt_interface: DefId,
    /// `du_t3_core::Dtt::CanCall`.
    pub dtt_can_call: DefId,
    /// `du_t3_core::Dtt::ComputeBlock`.
    pub dtt_compute_block: DefId,
    /// `du_t3_core::Dtt::MatchInput`.
    pub dtt_match_input: DefId,
    /// `du_t3_core::Dtt::ArmCheck`.
    pub dtt_arm_check: DefId,
    /// `du_t3_core::Dtt::ReturnCheck`.
    pub dtt_return_check: DefId,
    /// `du_t3_core::Dtt::ExprKind` meta-domain module `DefId`.
    pub expr_kind_mod: DefId,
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

/// Fixed `DefId`s of `du_t3::std` domains and constructors for exact
/// `DefId`-based literal pretty-printing (`TNat`, `TFin`, `TList`, `TVec`).
#[derive(Clone, Debug)]
pub struct StdDefs {
    /// `du_t3::std::TNat` domain.
    pub tnat: ZenumId,
    /// `du_t3::std::TNat::Zero`.
    pub tnat_zero: DefId,
    /// `du_t3::std::TNat::Succ`.
    pub tnat_succ: DefId,
    /// `du_t3::std::TFin` domain.
    pub tfin: ZenumId,
    /// `du_t3::std::TFin::FZero`.
    pub tfin_fzero: DefId,
    /// `du_t3::std::TFin::FSucc`.
    pub tfin_fsucc: DefId,
    /// `du_t3::std::TList` domain.
    pub tlist: ZenumId,
    /// `du_t3::std::TList::Nil`.
    pub tlist_nil: DefId,
    /// `du_t3::std::TList::Cons`.
    pub tlist_cons: DefId,
    /// `du_t3::std::TVec` domain.
    pub tvec: ZenumId,
    /// `du_t3::std::TVec::VNil`.
    pub tvec_vnil: DefId,
    /// `du_t3::std::TVec::VCons`.
    pub tvec_vcons: DefId,
}

/// Structural ABI violation discovered during Phase 1 collection (for example a
/// domain lacking its mandatory `AsTrait` / `Motive` / `Matcher` / `HasElim`,
/// or a `ComputeBlock` lacking `__Return`).
#[derive(Clone, Debug)]
pub struct AbiError {
    /// Span of the offending domain or block.
    pub span: Span,
    /// Surface-level `[dtt]` error message.
    pub message: String,
}

/// One classified `impl Dtt::Expr` entry discovered during the unified pass.
#[derive(Clone, Debug)]
pub struct ExprEntry<'tcx> {
    /// The `Self` ADT `DefId` implementing `Dtt::Expr`.
    pub def_id: DefId,
    /// The `impl Dtt::Expr` `DefId`.
    pub impl_def_id: DefId,
    /// Immediate enclosing module `DefId` of `def_id`.
    pub mod_id: DefId,
    /// Definition span of `def_id`.
    pub span: Span,
    /// Deep-embedded, statically type-safe [`ExprKind`] tree.
    pub kind: ExprKind<'tcx>,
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

/// Discovered `zenum` inductive domain.
#[derive(Clone, Debug)]
pub struct ZenumDef {
    /// Typed `zenum` module ID.
    pub id: ZenumId,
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
    /// `intro` submodule (`None` for uninhabited `zenum`s such as `Void`).
    pub intro_mod: Option<DefId>,
    /// `elim::Matcher` trait `DefId`.
    pub matcher_trait: DefId,
    /// `elim::Motive` trait `DefId`.
    pub motive_trait: DefId,
    /// `elim::HasElim` trait `DefId`.
    pub has_elim: DefId,
    /// `elim::HasElim::Elim` associated type `DefId`.
    pub elim_assoc: DefId,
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
    /// Whether the trait supplies a default body / value for the item.
    pub has_default: bool,
}

/// Discovered `zstruct` record domain.
#[derive(Clone, Debug)]
pub struct ZstructDef {
    /// Typed `zstruct` module ID.
    pub id: ZstructId,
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
    /// `elim::Matcher` trait `DefId`.
    pub matcher_trait: DefId,
    /// `elim::Motive` trait `DefId`.
    pub motive_trait: DefId,
    /// `elim::HasElim` trait `DefId`.
    pub has_elim: DefId,
    /// `elim::HasElim::Elim` associated type `DefId`.
    pub elim_assoc: DefId,
    /// `AsDynTrait` trait `DefId` (if emitted).
    pub as_dyn_trait: Option<DefId>,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Data`.
    pub data: DefId,
    /// Canonical `impl InferType for Data<...>` carrying `Data`'s bounds.
    pub data_infer_impl: Option<DefId>,
    /// Declared record items (`type`, `const`, `fn`).
    pub items: Vec<StructItemDef>,
}

/// Discovered `decl zfn` Pi function-signature domain.
#[derive(Clone, Debug)]
pub struct DeclZfnDef {
    /// Typed `decl zfn` module ID.
    pub id: DeclZfnId,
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
    /// `elim::Matcher` trait `DefId`.
    pub matcher_trait: DefId,
    /// `elim::Motive` trait `DefId`.
    pub motive_trait: DefId,
    /// `elim::HasElim` trait `DefId`.
    pub has_elim: DefId,
    /// `elim::HasElim::Elim` associated type `DefId`.
    pub elim_assoc: DefId,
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

/// One lowered arm of a local `_match_k` module.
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

/// A duplicated match arm reported from a repeated `Arm{Ctor}` `Eval` / `Input` impl.
#[derive(Clone, Debug)]
pub struct DuplicateArm {
    /// Constructor name.
    pub name: Symbol,
    /// Span of the first arm.
    pub first_span: Span,
    /// Span of the repeated arm.
    pub span: Span,
}

/// Discovered standalone `zfn` clause-function (never a `_match_k`!).
#[derive(Clone, Debug)]
pub struct ZfnDef {
    /// Typed `zfn` module ID.
    pub id: ZfnId,
    /// Function name.
    pub name: Symbol,
    /// Surface span of the function.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Zero-generic `AsTerm` token struct `DefId`.
    pub as_term: DefId,
    /// The `App<...>` unevaluated application struct.
    pub app_struct: Option<DefId>,
    /// The public `CanCall` trait.
    pub can_call: Option<DefId>,
    /// `CanCall::Out` associated type `DefId`.
    pub out_assoc: Option<DefId>,
    /// The public `Call` alias.
    pub call_alias: Option<DefId>,
    /// `_ReturnCheck` trait `DefId` (for direct-body `zfn`s).
    pub return_check_trait: Option<DefId>,
    /// Body shape (`Direct` vs top-level parameter `Match`).
    pub body: ZfnBody,
    /// All `_match_k` modules owned by this `zfn`.
    pub matches: Vec<MatchId>,
    /// All `_block_k` compute blocks owned by this `zfn`.
    pub blocks: Vec<BlockId>,
    /// All `_struct_k` struct literals owned by this `zfn`.
    pub struct_lits: Vec<StructLitId>,
    /// All named typed holes (`?name`) declared inside this `zfn`.
    pub holes: Vec<HoleId>,
}

/// Discovered `_match_k` capture module (separate from [`ZfnDef`]).
#[derive(Clone, Debug)]
pub struct MatchDef<'tcx> {
    /// Typed `_match_k` module ID.
    pub id: MatchId,
    /// Module name (`_match_0`, `_match_1`, ...).
    pub name: Symbol,
    /// Surface span of the `match` keyword.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Enclosing standalone `zfn`.
    pub root_fn: ZfnId,
    /// Immediate enclosing module (`Zfn`, `Match`, `Block`, or `StructLit`).
    pub owner: MatchOwner,
    /// `true` iff this `_match_0` is the direct body of `ZfnBody::Match` on `root_fn`.
    pub is_top_match: bool,
    /// Resolved scrutinee domain ID.
    pub scrut_dom: DomainId,
    /// Scrutinee classification (`Param` vs `Expr`), recovered from `tcx`.
    pub scrut: MatchScrut<'tcx>,
    /// ATB index names explicitly bound on `impl Dom::Motive`.
    pub match_atbs: Vec<Symbol>,
    /// `_match_k::Matcher` carrier struct `DefId`.
    pub matcher_struct: DefId,
    /// `_match_k::Input` trait `DefId`.
    pub input_trait: Option<DefId>,
    /// `_match_k::ArmCheck` trait `DefId`.
    pub arm_check_trait: Option<DefId>,
    /// `impl Dom::Matcher for _match_k::Matcher`.
    pub matcher_impl: Option<LocalDefId>,
    /// Match arms in declaration order.
    pub arms: Vec<ArmDef<'tcx>>,
    /// Repeated match arms.
    pub duplicate_arms: Vec<DuplicateArm>,
}

/// Discovered `_block_k` compute-block module.
#[derive(Clone, Debug)]
pub struct BlockDef<'tcx> {
    /// Typed `_block_k` module ID.
    pub id: BlockId,
    /// Enclosing standalone `zfn` (recovered from `Dtt::ExprKind::Block<Fn>`).
    pub owner_fn: ZfnId,
    /// Surface span of the compute block.
    pub span: Span,
    /// `ComputeBlock` trait `DefId`.
    pub compute_trait: DefId,
    /// `Capture` supertrait `DefId` of `ComputeBlock`.
    pub capture_trait: Option<DefId>,
    /// `ComputeBlock::__Return` associated type `DefId`.
    pub return_assoc: DefId,
    /// `impl ComputeBlock for LocalCapture<...>` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Non-lifetime generic args of `LocalCapture<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
    /// Ordered `let` binding names (from `tcx.associated_items(compute_trait)`).
    pub let_names: Vec<Symbol>,
}

/// Discovered `_struct_k` struct-literal carrier module.
#[derive(Clone, Debug)]
pub struct StructLitDef<'tcx> {
    /// Typed `_struct_k` module ID.
    pub id: StructLitId,
    /// Enclosing standalone `zfn`.
    pub owner_fn: ZfnId,
    /// Surface span of the struct literal.
    pub span: Span,
    /// Target `zstruct` domain ID (recovered from `Dtt::ExprKind::StructCarrier<Of>`).
    pub target_dom: ZstructId,
    /// Instantiated `Dom::Interface<TArgs...>` trait ref on `Carrier`.
    pub iface_trait_ref: ty::TraitRef<'tcx>,
    /// `impl Interface for Carrier<...>` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Non-lifetime generic args of `Carrier<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
}

/// Discovered ad-hoc signature attachment (`impl ... [Handle =] Zfn<...> as Sig<...>(...)`).
#[derive(Clone, Debug)]
pub struct AttachmentDef<'tcx> {
    /// Typed `adapters::pi_<hash>` module ID.
    pub id: AttachmentId,
    /// Target `decl zfn` signature ID.
    pub sig_id: DeclZfnId,
    /// Attached standalone `zfn` or named handle target.
    pub target: ZfnTarget,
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
    /// Target domain ID.
    pub dom_id: DomainId,
    /// `Self` type of the impl.
    pub self_ty: Ty<'tcx>,
    /// Span of the impl.
    pub span: Span,
}
