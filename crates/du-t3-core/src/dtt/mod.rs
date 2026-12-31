//! The self-hosted `Dtt` meta-domain (`ExprKind`, the core judgements, the
//! global marker supertraits classifying every emitted ABI trait, and the
//! purely-syntactic `BelowPair` course-of-values primitives).

pub use crate::{Eval, Expr, HasEval, InferType, IsDefEq, Normalizes, OfType, Type};

/// Private seal ensuring only `Dtt::Evaluator` implements `Dtt::CanCompute`.
mod compute_seal {
    /// Sealed witness for `Dtt::CanCompute`.
    pub trait Sealed {}
}

/// Sealed kernel singleton evaluating every `{Expr}__CanCall` judgement.
pub struct Evaluator;

impl compute_seal::Sealed for Evaluator {}

/// Sealed marker supertrait for every `{Expr}__CanCall` computation trait.
pub trait CanCompute: compute_seal::Sealed {}

impl CanCompute for Evaluator {}

/// Global marker supertrait for every DTT domain's `intro::Intro`.
pub trait Intro {}
impl<T: ?Sized> Intro for T {}

/// Global marker supertrait for every DTT domain's `elim` eliminators.
pub trait Elim {}
impl<T: ?Sized> Elim for T {}

/// Global marker supertrait for every DTT domain's `elim::small::Elim`.
pub trait SmallEliminator: Elim {}
impl<T: ?Sized> SmallEliminator for T {}

/// Global marker supertrait for every DTT domain's `elim::large::Elim`.
pub trait LargeEliminator: Elim {}
impl<T: ?Sized> LargeEliminator for T {}

/// Global marker supertrait for every DTT domain's `Term`.
pub trait Term {}
impl<T: ?Sized> Term for T {}

/// Global marker supertrait for every DTT domain's `Value` (evaluated normal forms).
pub trait Value {}
impl<T: ?Sized> Value for T {}

/// Global marker supertrait for every DTT domain's `elim` motives.
pub trait Motive {}
impl<T: ?Sized> Motive for T {}

/// Global marker supertrait for every DTT domain's `elim::small::Motive`.
pub trait SmallMotive: Motive {}
impl<T: ?Sized> SmallMotive for T {}

/// Global marker supertrait for every DTT domain's `elim::large::Motive`.
pub trait LargeMotive: Motive {}
impl<T: ?Sized> LargeMotive for T {}

/// Global marker supertrait for every DTT domain's `elim` matchers.
pub trait Matcher {}
impl<T: ?Sized> Matcher for T {}

/// Global marker supertrait for every DTT domain's `elim::small::Matcher`.
pub trait SmallMatcher: Matcher {}
impl<T: ?Sized> SmallMatcher for T {}

/// Global marker supertrait for every DTT domain's `elim::large::Matcher`.
pub trait LargeMatcher: Matcher {}
impl<T: ?Sized> LargeMatcher for T {}

/// Global marker supertrait for every DTT domain's `elim::large::LargerType`.
pub trait LargerType {}
impl<T: ?Sized> LargerType for T {}

/// Global marker supertrait for every DTT domain's `elim::large::LargeInfer`.
pub trait LargeInfer {}
impl<T: ?Sized> LargeInfer for T {}

/// Global marker supertrait for every `zstruct` `intro::Interface`.
pub trait Interface {}
impl<T: ?Sized> Interface for T {}

/// Global marker supertrait for every `decl zfn` Pi `intro::Interface`.
pub trait PiInterface {}
impl<T: ?Sized> PiInterface for T {}

/// Global marker supertrait for every `decl zfn` uniform argument bound carrier (`intro::__Arg_k`).
pub trait PiArg {}
impl<T: ?Sized> PiArg for T {}

/// Global marker supertrait for every `decl zfn` uniform `Apply` precondition carrier (`intro::__ApplyWhere`).
pub trait PiApplyWhere: CanCompute {}
impl PiApplyWhere for Evaluator {}

/// Global marker supertrait for every `_block_k::Block__CanCall`.
pub trait ComputeBlock {}
impl<T: ?Sized> ComputeBlock for T {}

/// Global marker supertrait for every `_block_k::_Let_d` topological-frontier
/// compute-block layer trait.
pub trait ComputeBlockLayer: CanCompute {}
impl ComputeBlockLayer for Evaluator {}

/// Global marker supertrait for every `_match_k::Input`.
pub trait MatchInput {}
impl<T: ?Sized> MatchInput for T {}

/// Global marker supertrait for every `_match_k::ArmCheck`.
pub trait ArmCheck {}
impl<T: ?Sized> ArmCheck for T {}

/// Global marker supertrait for every `zfn::_ReturnCheck` and `decl zfn::ReturnCheck`.
pub trait ReturnCheck {}
impl<T: ?Sized> ReturnCheck for T {}

/// Global marker supertrait for every recursive domain's `below::MotiveFamily`.
pub trait BelowMotiveFamily {}
impl<T: ?Sized> BelowMotiveFamily for T {}

/// Global marker supertrait for every recursive domain's `below::BRecStep`.
pub trait BRecStep {}
impl<T: ?Sized> BRecStep for T {}

/// The 32-constructor relational syntactic kind of every `Expr` (`Zenum`,
/// `ZenumCtor`, `Zstruct`, `ZstructData`, `Pi`, `PiLambda`, `Zfn`, `ZfnApp`,
/// `PiApp`, `Motive`, `Matcher`, `MatchArm`, `StructCarrier`, `Block`, `Match`,
/// `PiMotiveStep`, `PiMotiveLam`, `MatchAsType`, `TypeSort`,
/// `IndexPlaceholder`, `Hole`, `SortBump`, `SortWrap`, `DefaultMotive`,
/// `BelowLargeMatcher`, `BRecMotive`, `BRecMatcher`, `BelowMotiveFamily`,
/// `BRecStepImpl`, `BelowPairType`, `BelowPair`, `BelowEntry`), bootstrapped
/// with the uniform `{formation, intro, elim, conv}` `zenum` MLTT ABI so any
/// expression can be classified before querying evaluation.
#[path = "expr_kind/mod.rs"]
pub mod ExprKind;

/// Type former for Lean-style course-of-values `PProd A B` pairs (purely
/// syntactic `Expr` payloads; no `Normalizes` required on pair elements).
pub struct BelowPairType<A, B>(::core::marker::PhantomData<fn() -> (A, B)>);

impl<A, B> Expr for BelowPairType<A, B> {
    type __DttExprKind = ExprKind::BelowPairType;
}

impl<A: HasEval, B: HasEval> HasEval for BelowPairType<A, B> {
    type __NF = BelowPairType<Eval<A>, Eval<B>>;
}

impl<A: Type, B: Type> Type for BelowPairType<A, B> {}

/// Purely syntactic course-of-values pair `PProd.mk fst snd : PProd A B`
/// inferring `BelowPairType<Fst::Type, Snd::Type>` with zero `Normalizes`
/// bounds on `Fst` or `Snd`.
pub struct BelowPair<Fst, Snd>(::core::marker::PhantomData<fn() -> (Fst, Snd)>);

impl<Fst, Snd> Expr for BelowPair<Fst, Snd> {
    type __DttExprKind = ExprKind::BelowPair;
}

impl<Fst: InferType, Snd: InferType> InferType for BelowPair<Fst, Snd> {
    type Type = BelowPairType<Fst::Type, Snd::Type>;
}

/// Lazy head evaluation on a `BelowPair`: evaluates only `.1` (`Fst`), leaving
/// `.2` (unused course-of-values sub-term thunks) completely unevaluated.
impl<Fst: HasEval, Snd> HasEval for BelowPair<Fst, Snd> {
    type __NF = Eval<Fst>;
}

/// Purely syntactic projections `.1` (`Fst`) and `.2` (`Snd`) on a `BelowPair`,
/// carrying their exact inferred types (`FstTy`, `SndTy`) with zero type parameters.
pub trait BelowPairProj {
    /// Inferred `Type` of the first element.
    type FstTy: Type;
    /// Inferred `Type` of the second element.
    type SndTy: Type;
    /// First projection (`.1 : FstTy`).
    type Fst: InferType<Type: IsDefEq<Self::FstTy>>;
    /// Second projection (`.2 : SndTy`).
    type Snd: InferType<Type: IsDefEq<Self::SndTy>>;
}

impl<Fst: InferType, Snd: InferType> BelowPairProj for BelowPair<Fst, Snd> {
    type FstTy = Fst::Type;
    type SndTy = Snd::Type;
    type Fst = Fst;
    type Snd = Snd;
}

/// Tags a `Below` entry with the exact strict sub-term `SubTerm` it represents.
pub struct BelowEntry<SubTerm, Ans>(::core::marker::PhantomData<fn() -> (SubTerm, Ans)>);

impl<SubTerm, Ans> Expr for BelowEntry<SubTerm, Ans> {
    type __DttExprKind = ExprKind::BelowEntry;
}

/// Witness that `Target` is a structurally smaller sub-term present in the
/// course-of-values `Below` table `Self`. Unsatisfied (`E0277` at definition
/// time) whenever a recursive call targets a non-smaller term (such as `Zero`,
/// `Succ<K>`, or `Succ<Succ<K>>` inside a `Succ<K>` arm).
#[diagnostic::on_unimplemented(
    message = "`{Target}` is not a structurally smaller sub-term available in `{Self}`",
    label = "non-structural / potentially non-terminating recursive call rejected by `below`",
    note = "course-of-values `below` recursion stores answers only for structurally smaller sub-terms: make the recursive call target a strict sub-term of the scrutinee (e.g. a pattern-bound field rather than `Succ<...>` of the whole argument)"
)]
pub trait BelowLookup<Target> {
    /// The recursive answer stored for `Target`.
    type Ans;
}

impl<Target, Ans, Rest> BelowLookup<Target> for BelowPair<BelowEntry<Target, Ans>, Rest> {
    type Ans = Ans;
}

/// Trait-reflected Macro IR payload emitted inside `#[cfg(du_t3_dump_ir)]`
/// marker modules by `du_t3::program!` so `cargo du-t3 analysis --stage macro`
/// can collect local and cross-crate Macro IR with zero filesystem side effects.
pub trait MacroIrMeta {
    /// Serialized JSON snapshot of one `du_t3::program!` invocation.
    const JSON: &'static str;
}
