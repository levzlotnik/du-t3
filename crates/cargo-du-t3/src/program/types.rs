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
    AttachmentId, BlockId, DeclZfnId, DomainId, HoleId, MatchId, MatchKind, MatchOwner, MatchScrut,
    StructLitId, ZenumId, ZfnBody, ZfnId, ZfnTarget, ZstructId,
};

/// Fixed `DefId`s of the `du_t3_core` kernel traits, `Dtt::Evaluator`, 27
/// global marker supertraits, `Dtt::BelowPairProj`, and all 32 `Dtt::ExprKind`
/// tags.
#[derive(Clone, Debug)]
pub struct KernelDefs {
    /// Crate number of the kernel crate (`du_t3_core`).
    pub kernel_crate: CrateNum,
    /// `du_t3_core::Expr`.
    pub expr_trait: DefId,
    /// `du_t3_core::Expr::__DttExprKind`.
    pub expr_kind_assoc: DefId,
    /// `du_t3_core::HasEval`.
    pub has_eval_trait: DefId,
    /// `du_t3_core::HasEval::__NF`.
    pub nf_assoc: DefId,
    /// `du_t3_core::Normalizes`.
    pub normal_form_trait: DefId,
    /// `du_t3_core::IsDefEq`.
    pub is_def_eq: DefId,
    /// `du_t3_core::Type`.
    pub type_trait: DefId,
    /// `du_t3_core::InferType`.
    pub infer_type: DefId,
    /// `du_t3_core::InferType::Type`.
    pub infer_type_assoc: DefId,
    /// `du_t3_core::OfType`.
    pub of_type: DefId,
    /// `du_t3_core::Dtt::Evaluator`.
    pub dtt_evaluator: DefId,
    /// `du_t3_core::Dtt::CanCompute`.
    pub dtt_can_compute: DefId,
    /// `du_t3_core::Dtt::Intro`.
    pub dtt_intro: DefId,
    /// `du_t3_core::Dtt::Elim`.
    pub dtt_elim: DefId,
    /// `du_t3_core::Dtt::SmallEliminator`.
    pub dtt_small_elim: DefId,
    /// `du_t3_core::Dtt::LargeEliminator`.
    pub dtt_large_elim: DefId,
    /// `du_t3_core::Dtt::Value` (the canonical normal-form marker; the field
    /// name is historical).
    pub dtt_canonical: DefId,
    /// `du_t3_core::Dtt::Term`.
    pub dtt_term: DefId,
    /// `du_t3_core::Dtt::Expr` (the `Expr`-color marker used to build the
    /// `value_to_domain` index; the field name is historical).
    pub dtt_value: DefId,
    /// `du_t3_core::Dtt::Motive`.
    pub dtt_motive: DefId,
    /// `du_t3_core::Dtt::SmallMotive`.
    pub dtt_small_motive: DefId,
    /// `du_t3_core::Dtt::LargeMotive`.
    pub dtt_large_motive: DefId,
    /// `du_t3_core::Dtt::Matcher`.
    pub dtt_matcher: DefId,
    /// `du_t3_core::Dtt::SmallMatcher`.
    pub dtt_small_matcher: DefId,
    /// `du_t3_core::Dtt::LargeMatcher`.
    pub dtt_large_matcher: DefId,
    /// `du_t3_core::Dtt::LargerType`.
    pub dtt_larger_type: DefId,
    /// `du_t3_core::Dtt::LargeInfer`.
    pub dtt_large_infer: DefId,
    /// `du_t3_core::Dtt::Interface`.
    pub dtt_interface: DefId,
    /// `du_t3_core::Dtt::PiInterface`.
    pub dtt_pi_interface: DefId,
    /// `du_t3_core::Dtt::PiArg`.
    pub dtt_pi_arg: DefId,
    /// `du_t3_core::Dtt::PiApplyWhere`.
    pub dtt_pi_apply_where: DefId,
    /// `du_t3_core::Dtt::ComputeBlock`.
    pub dtt_compute_block: DefId,
    /// `du_t3_core::Dtt::ComputeBlockLayer`.
    pub dtt_compute_block_layer: DefId,
    /// `du_t3_core::Dtt::MatchInput`.
    pub dtt_match_input: DefId,
    /// `du_t3_core::Dtt::ArmCheck`.
    pub dtt_arm_check: DefId,
    /// `du_t3_core::Dtt::ReturnCheck`.
    pub dtt_return_check: DefId,
    /// `du_t3_core::Dtt::BelowMotiveFamily`.
    pub dtt_below_motive_family: DefId,
    /// `du_t3_core::Dtt::BRecStep`.
    pub dtt_brec_step: DefId,
    /// `du_t3_core::Dtt::BelowPairProj`.
    pub below_pair_proj: DefId,
    /// `du_t3_core::Dtt::BelowPairProj::Fst`.
    pub below_pair_fst_assoc: DefId,
    /// `du_t3_core::Dtt::BelowLookup`.
    pub below_lookup: DefId,
    /// `du_t3_core::Dtt::MacroIrMeta` (optional for older kernels).
    pub macro_ir_meta: Option<DefId>,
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
    /// `Dtt::ExprKind::Match`.
    pub expr_kind_match: DefId,
    /// `Dtt::ExprKind::PiMotiveStep`.
    pub expr_kind_pi_motive_step: DefId,
    /// `Dtt::ExprKind::PiMotiveLam`.
    pub expr_kind_pi_motive_lam: DefId,
    /// `Dtt::ExprKind::MatchAsType`.
    pub expr_kind_match_as_type: DefId,
    /// `Dtt::ExprKind::TypeSort`.
    pub expr_kind_type_sort: DefId,
    /// `Dtt::ExprKind::IndexPlaceholder`.
    pub expr_kind_index_placeholder: DefId,
    /// `Dtt::ExprKind::Hole`.
    pub expr_kind_hole: DefId,
    /// `Dtt::ExprKind::SortBump`.
    pub expr_kind_sort_bump: DefId,
    /// `Dtt::ExprKind::SortWrap`.
    pub expr_kind_sort_wrap: DefId,
    /// `Dtt::ExprKind::DefaultMotive`.
    pub expr_kind_default_motive: DefId,
    /// `Dtt::ExprKind::BelowLargeMatcher`.
    pub expr_kind_below_large_matcher: DefId,
    /// `Dtt::ExprKind::BRecMotive`.
    pub expr_kind_brec_motive: DefId,
    /// `Dtt::ExprKind::BRecMatcher`.
    pub expr_kind_brec_matcher: DefId,
    /// `Dtt::ExprKind::BelowMotiveFamily`.
    pub expr_kind_below_motive_family: DefId,
    /// `Dtt::ExprKind::BRecStepImpl`.
    pub expr_kind_brec_step_impl: DefId,
    /// `Dtt::ExprKind::BelowPairType`.
    pub expr_kind_below_pair_type: DefId,
    /// `Dtt::ExprKind::BelowPair`.
    pub expr_kind_below_pair: DefId,
    /// `Dtt::ExprKind::BelowEntry`.
    pub expr_kind_below_entry: DefId,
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
/// domain lacking its mandatory `Intro` / `Canonical` / `Term` / `Value` /
/// `elim::small` / `elim::large` traits, or a `ComputeBlock` lacking `__Dtt_Block_Out`).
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
    /// Canonical `impl InferType for Ctor<...>` `DefId` (weakened bounds).
    pub infer_impl: Option<DefId>,
    /// Canonical `impl HasEval for Ctor<...>` `DefId` carrying the
    /// constructor's declared surface (`Value`) bounds.
    pub normal_form_impl: Option<DefId>,
    /// Canonical `impl Intro for Ctor<...>` `DefId` carrying index assignments.
    pub intro_impl: Option<DefId>,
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
    /// `intro::Intro`.
    pub intro_trait: DefId,
    /// `Canonical`.
    pub canonical_trait: DefId,
    /// `Term`.
    pub term_trait: DefId,
    /// `Value`.
    pub value_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule (`None` for uninhabited `zenum`s such as `Void`).
    pub intro_mod: Option<DefId>,
    /// `elim::small::Motive` trait `DefId` (or `elim::Motive` for `Dtt::ExprKind`).
    pub small_motive_trait: DefId,
    /// `elim::small::Matcher` trait `DefId` (or `elim::Matcher` for `Dtt::ExprKind`).
    pub small_matcher_trait: DefId,
    /// `elim::small::Elim` trait `DefId` (or `elim::Elim` for `Dtt::ExprKind`).
    pub small_elim_trait: DefId,
    /// `elim::small::Elim::Rec` associated type `DefId`.
    pub small_elim_assoc: DefId,
    /// `elim::large::Motive` trait `DefId` (`None` only for `Dtt::ExprKind`).
    pub large_motive_trait: Option<DefId>,
    /// `elim::large::Matcher` trait `DefId`.
    pub large_matcher_trait: Option<DefId>,
    /// `elim::large::Elim` trait `DefId`.
    pub large_elim_trait: Option<DefId>,
    /// `elim::large::Elim::Rec` associated type `DefId`.
    pub large_elim_assoc: Option<DefId>,
    /// `elim::large::LargerType` trait `DefId`.
    pub larger_type_trait: Option<DefId>,
    /// `elim::large::LargeInfer` trait `DefId`.
    pub large_infer_trait: Option<DefId>,
    /// `elim::large::LargeInfer::__DttUnwrap` associated type `DefId`.
    pub large_unwrap_assoc: Option<DefId>,
    /// `below::BRecMatcher` struct `DefId` (for recursive `zenum`s).
    pub below_brec_matcher: Option<DefId>,
    /// `below::BRecStep` trait `DefId` (for recursive `zenum`s).
    pub below_brec_step: Option<DefId>,
    /// `below::MotiveFamily` trait `DefId` (for recursive `zenum`s).
    pub below_motive_family: Option<DefId>,
    /// `below::BelowLargeMatcher` struct `DefId` (for recursive `zenum`s).
    pub below_large_matcher: Option<DefId>,
    /// Declared ATB index names from `intro::Intro` (empty for non-indexed `zenum`s).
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
    /// `intro::Intro`.
    pub intro_trait: DefId,
    /// `Canonical`.
    pub canonical_trait: DefId,
    /// `Term`.
    pub term_trait: DefId,
    /// `Value`.
    pub value_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// `elim::small::Motive` trait `DefId`.
    pub small_motive_trait: DefId,
    /// `elim::small::Matcher` trait `DefId`.
    pub small_matcher_trait: DefId,
    /// `elim::small::Elim` trait `DefId`.
    pub small_elim_trait: DefId,
    /// `elim::small::Elim::Rec` associated type `DefId`.
    pub small_elim_assoc: DefId,
    /// `elim::large::Motive` trait `DefId`.
    pub large_motive_trait: Option<DefId>,
    /// `elim::large::Matcher` trait `DefId`.
    pub large_matcher_trait: Option<DefId>,
    /// `elim::large::Elim` trait `DefId`.
    pub large_elim_trait: Option<DefId>,
    /// `elim::large::Elim::Rec` associated type `DefId`.
    pub large_elim_assoc: Option<DefId>,
    /// `elim::large::LargerType` trait `DefId`.
    pub larger_type_trait: Option<DefId>,
    /// `elim::large::LargeInfer` trait `DefId`.
    pub large_infer_trait: Option<DefId>,
    /// `elim::large::LargeInfer::__DttUnwrap` associated type `DefId`.
    pub large_unwrap_assoc: Option<DefId>,
    /// `AsDynTrait` trait `DefId` (if emitted).
    pub as_dyn_trait: Option<DefId>,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Data`.
    pub data: DefId,
    /// Canonical `impl InferType for Data<...>`.
    pub data_infer_impl: Option<DefId>,
    /// Canonical `impl HasEval for Data<...>` carrying `I: Interface<...>`.
    pub data_normal_form_impl: Option<DefId>,
    /// Nominal field projection structs (`Dom::Field<..., R>`) tagged with `ZstructData`.
    pub field_projections: Vec<DefId>,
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
    /// `intro::Intro`.
    pub intro_trait: DefId,
    /// `Canonical`.
    pub canonical_trait: DefId,
    /// `Term`.
    pub term_trait: DefId,
    /// `Value`.
    pub value_trait: DefId,
    /// `formation::Gate`.
    pub gate: Option<DefId>,
    /// `formation::seal::Sealed`.
    pub sealed: Option<DefId>,
    /// `intro` submodule.
    pub intro_mod: DefId,
    /// `elim::small::Motive` trait `DefId`, if present.
    pub small_motive_trait: Option<DefId>,
    /// `elim::small::Matcher` trait `DefId`, if present.
    pub small_matcher_trait: Option<DefId>,
    /// `elim::small::Elim` trait `DefId`, if present.
    pub small_elim_trait: Option<DefId>,
    /// `elim::small::Elim::Rec` associated type `DefId`, if present.
    pub small_elim_assoc: Option<DefId>,
    /// `elim::large::Motive` trait `DefId`.
    pub large_motive_trait: Option<DefId>,
    /// `elim::large::Matcher` trait `DefId`.
    pub large_matcher_trait: Option<DefId>,
    /// `elim::large::Elim` trait `DefId`.
    pub large_elim_trait: Option<DefId>,
    /// `elim::large::Elim::Rec` associated type `DefId`.
    pub large_elim_assoc: Option<DefId>,
    /// `elim::large::LargerType` trait `DefId`.
    pub larger_type_trait: Option<DefId>,
    /// `elim::large::LargeInfer` trait `DefId`.
    pub large_infer_trait: Option<DefId>,
    /// `elim::large::LargeInfer::__DttUnwrap` associated type `DefId`.
    pub large_unwrap_assoc: Option<DefId>,
    /// `intro::Interface`.
    pub iface: DefId,
    /// `intro::Lambda`.
    pub lambda: DefId,
    /// `App` application carrier struct (tagged with `Dtt::ExprKind::PiApp`).
    pub app_struct: Option<DefId>,
    /// Canonical `impl HasEval for App<...>` carrying the surface `Value` bounds.
    pub app_normal_form_impl: Option<DefId>,
    /// The 0-generic `Input` telescope trait of the signature.
    pub input_trait: Option<DefId>,
    /// The 0-generic `ReturnCheck` trait of the signature.
    pub return_check: Option<DefId>,
}

/// One lowered arm of a local `_match_k` module.
#[derive(Clone, Debug)]
pub struct ArmDef<'tcx> {
    /// Constructor name (the `Matcher` / `BRecStep` associated-type name).
    pub name: Symbol,
    /// The `Arm{Ctor}` carrier struct `DefId` (`None` for `MatchKind::Large`).
    pub arm_struct: Option<DefId>,
    /// Surface span of the arm.
    pub span: Span,
    /// The constructor applied to the arm's pattern parameters, expressed in
    /// the arm `Input` impl's generic parameter space (`None` for `Large` / `LargeBelow`).
    pub scrut_ty: Option<Ty<'tcx>>,
    /// `impl Input for Arm{Ctor}<...>` (`None` for `Large` / `LargeBelow`).
    pub input_impl: Option<LocalDefId>,
    /// `impl HasEval for Arm{Ctor}<...>` (`None` for `=> !`, `Large`, or `LargeBelow`).
    pub eval_impl: Option<LocalDefId>,
    /// `impl ArmCheck for Arm{Ctor}<...>` (`None` for `=> !`, `Large`, or `LargeBelow`).
    pub arm_check_impl: Option<LocalDefId>,
    /// `impl LargeInfer for Arm{Ctor}<...>` (for `MatchKind::LargeBelow`).
    pub large_infer_impl: Option<LocalDefId>,
    /// Canonical `impl InferType for Arm{Ctor}<...>`.
    pub infer_impl: Option<DefId>,
    /// Direct `SortWrap<..., rhs>` RHS `Ty<'tcx>` on `impl large::Matcher` (for `MatchKind::Large`).
    pub large_rhs_ty: Option<Ty<'tcx>>,
}

/// A duplicated match arm reported from a repeated `Arm{Ctor}` `HasEval` / `Input` impl.
#[derive(Clone, Debug)]
pub struct DuplicateArm {
    /// Constructor name.
    pub name: Symbol,
    /// Span of the first arm.
    pub first_span: Span,
    /// Span of the repeated arm.
    pub span: Span,
}

/// Discovered standalone `zfn` clause-function (`pub struct Fn<...>` + hidden
/// `__du_t3_compute_<Fn>` module; never a `_match_k`!).
#[derive(Clone, Debug)]
pub struct ZfnDef {
    /// Typed hidden compute module ID (`__du_t3_compute_<Fn>`).
    pub id: ZfnId,
    /// Clean surface function name (from `app_struct`).
    pub name: Symbol,
    /// Surface span of the function.
    pub span: Span,
    /// Whether defined in the local crate.
    pub is_local: bool,
    /// Zero-generic `AsTerm` token struct `DefId`.
    pub as_term: DefId,
    /// The `#[doc(hidden)] pub struct Fn<...>` unevaluated application struct
    /// inside `__du_t3_compute_<Fn>`.
    pub app_struct: Option<DefId>,
    /// The documented surface `pub type Fn<...> = __du_t3_compute_<Fn>::Fn<...>`
    /// alias in the enclosing module.
    pub surface_alias: Option<DefId>,
    /// `impl InferType for Fn<...>` `DefId` (`None` for `MatchKind::Large`).
    pub infer_impl: Option<DefId>,
    /// `impl HasEval for Fn<...>` `DefId` (local or upstream; carries strong `Value` bounds).
    pub normal_form_impl: Option<DefId>,
    /// `impl Dom::Intro for Fn<...>` `DefId` (for indexed return types).
    pub intro_impl: Option<DefId>,
    /// `impl Type for Fn<...>` `DefId` (for `: Type`-returning functions).
    pub type_impl: Option<DefId>,
    /// Optional `__LocalEval` type alias `DefId` inside `__du_t3_compute_<Fn>`.
    pub step_alias: Option<DefId>,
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

impl ZfnDef {
    /// The `DefId` carrying the user-facing surface path (`Fn` or `Dom::Fn`),
    /// avoiding the hidden `__du_t3_compute_<Fn>` module segment.
    pub fn display_def_id(&self) -> DefId {
        self.surface_alias.or(self.app_struct).unwrap_or(self.id.0)
    }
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
    /// Lowering kind (`Small`, `SmallBelow`, `Large`, or `LargeBelow`).
    pub kind: MatchKind,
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
    /// ATB index names bound on `Motive` (from `Matcher::Motive` / `MotiveFamily::Motive` GAT params).
    pub match_atbs: Vec<Symbol>,
    /// `_match_k::Matcher` (or `_match_k::StepImpl` for `Below`) carrier struct `DefId`.
    pub matcher_struct: DefId,
    /// `_match_k::Input` trait `DefId` (`None` for `Large` / `LargeBelow`).
    pub input_trait: Option<DefId>,
    /// `_match_k::ArmCheck` trait `DefId` (`None` for `Large` / `LargeBelow`).
    pub arm_check_trait: Option<DefId>,
    /// `impl Dom::{small,large}::Matcher for Matcher` or `impl Dom::below::BRecStep for StepImpl`.
    pub matcher_impl: Option<LocalDefId>,
    /// `impl Dom::below::MotiveFamily for MotiveFam` (for `SmallBelow` / `LargeBelow`).
    pub motive_fam_impl: Option<LocalDefId>,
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
    /// `Block__CanCall` trait `DefId`.
    pub compute_trait: DefId,
    /// Optional `_Let_d` supertrait `DefId` of `Block__CanCall`.
    pub capture_trait: Option<DefId>,
    /// `Block__CanCall::__Dtt_Block_Out` associated type `DefId`.
    pub return_assoc: DefId,
    /// `impl Block__CanCall for Dtt::Evaluator` `LocalDefId`.
    pub impl_def_id: LocalDefId,
    /// Non-lifetime generic args of `Block<Caps...>` / `Block__CanCall<Caps...>`.
    pub carrier_args: &'tcx [GenericArg<'tcx>],
    /// Ordered `let` binding names (from `tcx.associated_items(compute_trait)` + layer traits).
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

/// Discovered Pi signature attachment (`impl zfn Sig { ... } for TargetExpr;`).
#[derive(Clone, Debug)]
pub struct AttachmentDef<'tcx> {
    /// Typed ID of the `impl Sig::Interface<...> for Target__Lambda` item.
    pub id: AttachmentId,
    /// Target `decl zfn` signature ID.
    pub sig_id: DeclZfnId,
    /// Attached standalone `zfn` or constructor lambda handle target.
    pub target: ZfnTarget,
    /// The `Target__Lambda` struct `DefId`.
    pub lambda_def: DefId,
    /// The `impl Sig::Interface<...> for Target__Lambda` `DefId`.
    pub iface_impl: DefId,
    /// Whether declared in the local crate.
    pub is_local: bool,
    /// Surface span of the attachment.
    pub span: Span,
    /// The `Target__Lambda` (`Zfn::AsTerm` or constructor lambda) type.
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
