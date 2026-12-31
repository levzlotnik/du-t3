//! `Dtt::ExprKind` — the 30-constructor relational syntactic kinds of every `Expr`.

use crate::{Dtt, HasEval, InferType, IsDefEq, Type};

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — canonical values are exactly the constructors.
    pub(super) mod seal {
        /// The seal trait: implemented only by `ExprKind`'s constructors.
        #[diagnostic::on_unimplemented(
            message = "`{Self}` cannot implement the `Sealed` trait of the `Dtt::ExprKind` meta-domain: it is closed to external implementors",
            label = "`Sealed` is closed outside the `Dtt::ExprKind` meta-domain",
            note = "only `ExprKind`'s own constructors are `Sealed`, preserving the DTT closed-world invariant"
        )]
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// Every sealed constructor passes the gate.
    impl<T: seal::Sealed> Gate for T {}

    /// The `ExprKind` type former.
    pub struct AsType;

    /// `ExprKind::AsType` is a `Zenum` type former expression.
    impl Dtt::Expr for AsType {
        type __DttExprKind = intro::Zenum;
    }

    /// `ExprKind::AsType` is already in normal form.
    impl HasEval for AsType {
        type __NF = Self;
    }

    /// `ExprKind::AsType` is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the `Intro` judgement and the 30 relational
/// syntactic expression kinds.
pub mod intro;

pub use intro::{
    BRecMatcher, BRecMotive, BRecStepImpl, BelowEntry, BelowLargeMatcher, BelowMotiveFamily,
    BelowPair, BelowPairType, Block, DefaultMotive, Hole, IndexPlaceholder, Intro, Match, MatchArm,
    MatchAsType, Matcher, Motive, Pi, PiApp, PiLambda, PiMotiveLam, PiMotiveStep, SortBump,
    SortWrap, StructCarrier, TypeSort, Zenum, ZenumCtor, Zfn, ZfnApp, Zstruct, ZstructData,
};

/// The elimination position: the motive, the exhaustive 30-arm matcher, and
/// the eliminator.
pub mod elim;

pub use elim::Elim;

/// Evaluated canonical normal-form `ExprKind` values (sealed).
pub trait Value:
    Dtt::Value + Elim + HasEval<__NF = Self> + formation::Gate
{
}

/// The blanket witness of `ExprKind::Value`.
impl<__Term: Elim + HasEval<__NF = Self> + formation::Gate> Value for __Term {}

/// Pure syntactic well-typed `ExprKind` terms.
pub trait Term: Dtt::Term + Intro + InferType<Type: IsDefEq<AsType>> {}

/// The blanket witness of `ExprKind::Term`.
impl<__Term: Intro + InferType<Type: IsDefEq<AsType>>> Term for __Term {}

/// Normalizable `ExprKind` expressions (normalization by evaluation).
pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}

/// The blanket witness of `ExprKind::Expr`.
impl<__Term: Term + HasEval<__NF: Value>> Expr for __Term {}

/// Sealed marker trait for the three domain type-former kinds: `Zenum`,
/// `Zstruct`, and `Pi`.
pub trait IsDomainKind: formation::seal::Sealed + Value {}

impl IsDomainKind for intro::Zenum {}
impl IsDomainKind for intro::Zstruct {}
impl IsDomainKind for intro::Pi {}

/// Sealed marker trait for the three motive kinds for domain `Dom`:
/// `Motive<Dom>`, `DefaultMotive<Dom>`, and `BRecMotive<Dom>`.
pub trait IsMotiveKind<Dom: Dtt::Expr<__DttExprKind: IsDomainKind>>:
    formation::seal::Sealed + Value
{
}

impl<Dom: Dtt::Expr<__DttExprKind: IsDomainKind>> IsMotiveKind<Dom> for intro::Motive<Dom> {}
impl<Dom: Dtt::Expr<__DttExprKind: IsDomainKind>> IsMotiveKind<Dom> for intro::DefaultMotive<Dom> {}
impl<Dom: Dtt::Expr<__DttExprKind = intro::Zenum>> IsMotiveKind<Dom> for intro::BRecMotive<Dom> {}

/// Sealed marker trait for the two matcher/step kinds for `(Dom, M)`:
/// `Matcher<Dom, M>` and `BRecStepImpl<Dom, M>`.
pub trait IsMatcherKind<
    Dom: Dtt::Expr<__DttExprKind: IsDomainKind>,
    M: Dtt::Expr<__DttExprKind: IsMotiveKind<Dom>>,
>: formation::seal::Sealed + Value
{
}

impl<
    Dom: Dtt::Expr<__DttExprKind: IsDomainKind>,
    M: Dtt::Expr<__DttExprKind: IsMotiveKind<Dom>>,
> IsMatcherKind<Dom, M> for intro::Matcher<Dom, M>
{
}
impl<
    Dom: Dtt::Expr<__DttExprKind = intro::Zenum>,
    M: Dtt::Expr<__DttExprKind = intro::Motive<Dom>>,
> IsMatcherKind<Dom, M> for intro::BRecStepImpl<Dom, M>
{
}

/// Sealed marker trait for the eight expression kinds that can directly
/// enclose a named typed hole: `ZfnApp`, `MatchArm`, `Matcher`,
/// `BRecStepImpl`, `Block`, `Match`, `PiMotiveStep`, and `StructCarrier`.
pub trait IsHoleEnclosingKind: formation::seal::Sealed + Value {}

impl<Fn: Dtt::Expr<__DttExprKind = intro::Zfn>> IsHoleEnclosingKind for intro::ZfnApp<Fn> {}
impl<
    Dom: Dtt::Expr<__DttExprKind: IsDomainKind>,
    M: Dtt::Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Dtt::Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> IsHoleEnclosingKind for intro::MatchArm<Dom, M, Of>
{
}
impl<
    Dom: Dtt::Expr<__DttExprKind: IsDomainKind>,
    Of: Dtt::Expr<__DttExprKind: IsMotiveKind<Dom>>,
> IsHoleEnclosingKind for intro::Matcher<Dom, Of>
{
}
impl<
    Dom: Dtt::Expr<__DttExprKind = intro::Zenum>,
    M: Dtt::Expr<__DttExprKind = intro::Motive<Dom>>,
> IsHoleEnclosingKind for intro::BRecStepImpl<Dom, M>
{
}
impl<In: Dtt::Expr<__DttExprKind = intro::Zfn>> IsHoleEnclosingKind for intro::Block<In> {}
impl<In: Dtt::Expr<__DttExprKind = intro::Zfn>> IsHoleEnclosingKind for intro::Match<In> {}
impl<
    Dom: Dtt::Expr<__DttExprKind: IsDomainKind>,
    M: Dtt::Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Dtt::Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> IsHoleEnclosingKind for intro::PiMotiveStep<Dom, M, Of>
{
}
impl<Of: Dtt::Expr<__DttExprKind = intro::Zstruct>> IsHoleEnclosingKind for intro::StructCarrier<Of> {}

/// The conversion position: the eliminator on each of the 30 constructors.
pub mod conv {
    use super::elim::Matcher as ElimMatcher;
    use super::intro;
    use super::*;
    use crate::Expr;

    /// `Zenum` eliminates to its arm.
    impl Elim for intro::Zenum {
        type Rec<M: ElimMatcher> = M::Zenum;
    }
    /// `ZenumCtor` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Zenum>> Elim for intro::ZenumCtor<Of> {
        type Rec<M: ElimMatcher> = M::ZenumCtor<Of>;
    }
    /// `Zstruct` eliminates to its arm.
    impl Elim for intro::Zstruct {
        type Rec<M: ElimMatcher> = M::Zstruct;
    }
    /// `ZstructData` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Zstruct>> Elim for intro::ZstructData<Of> {
        type Rec<M: ElimMatcher> = M::ZstructData<Of>;
    }
    /// `Pi` eliminates to its arm.
    impl Elim for intro::Pi {
        type Rec<M: ElimMatcher> = M::Pi;
    }
    /// `PiLambda` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Pi>> Elim for intro::PiLambda<Of> {
        type Rec<M: ElimMatcher> = M::PiLambda<Of>;
    }
    /// `Zfn` eliminates to its arm.
    impl Elim for intro::Zfn {
        type Rec<M: ElimMatcher> = M::Zfn;
    }
    /// `ZfnApp` eliminates to its arm.
    impl<Fn: Expr<__DttExprKind = intro::Zfn>> Elim for intro::ZfnApp<Fn> {
        type Rec<M: ElimMatcher> = M::ZfnApp<Fn>;
    }
    /// `PiApp` eliminates to its arm.
    impl<Sig: Expr<__DttExprKind = intro::Pi>> Elim for intro::PiApp<Sig> {
        type Rec<M: ElimMatcher> = M::PiApp<Sig>;
    }
    /// `Motive` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Elim for intro::Motive<Dom> {
        type Rec<M: ElimMatcher> = M::Motive<Dom>;
    }
    /// `Matcher` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        Of: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    > Elim for intro::Matcher<Dom, Of>
    {
        type Rec<M: ElimMatcher> = M::Matcher<Dom, Of>;
    }
    /// `MatchArm` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
        Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
    > Elim for intro::MatchArm<Dom, M, Of>
    {
        type Rec<Mt: ElimMatcher> = Mt::MatchArm<Dom, M, Of>;
    }
    /// `StructCarrier` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Zstruct>> Elim for intro::StructCarrier<Of> {
        type Rec<M: ElimMatcher> = M::StructCarrier<Of>;
    }
    /// `Block` eliminates to its arm.
    impl<In: Expr<__DttExprKind = intro::Zfn>> Elim for intro::Block<In> {
        type Rec<M: ElimMatcher> = M::Block<In>;
    }
    /// `Match` eliminates to its arm.
    impl<In: Expr<__DttExprKind = intro::Zfn>> Elim for intro::Match<In> {
        type Rec<M: ElimMatcher> = M::Match<In>;
    }
    /// `PiMotiveStep` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
        Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
    > Elim for intro::PiMotiveStep<Dom, M, Of>
    {
        type Rec<Mt: ElimMatcher> = Mt::PiMotiveStep<Dom, M, Of>;
    }
    /// `PiMotiveLam` eliminates to its arm.
    impl<
        Sig: Expr<__DttExprKind = intro::Pi>,
        Fn: Expr<__DttExprKind = intro::Zfn>,
    > Elim for intro::PiMotiveLam<Sig, Fn>
    {
        type Rec<M: ElimMatcher> = M::PiMotiveLam<Sig, Fn>;
    }
    /// `MatchAsType` eliminates to its arm.
    impl Elim for intro::MatchAsType {
        type Rec<M: ElimMatcher> = M::MatchAsType;
    }
    /// `TypeSort` eliminates to its arm.
    impl Elim for intro::TypeSort {
        type Rec<M: ElimMatcher> = M::TypeSort;
    }
    /// `IndexPlaceholder` eliminates to its arm.
    impl Elim for intro::IndexPlaceholder {
        type Rec<M: ElimMatcher> = M::IndexPlaceholder;
    }
    /// `Hole` eliminates to its arm.
    impl<
        In: Expr<__DttExprKind = intro::Zfn>,
        Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>,
    > Elim for intro::Hole<In, Enclosing>
    {
        type Rec<M: ElimMatcher> = M::Hole<In, Enclosing>;
    }
    /// `SortBump` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Elim for intro::SortBump<Dom> {
        type Rec<M: ElimMatcher> = M::SortBump<Dom>;
    }
    /// `SortWrap` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Elim for intro::SortWrap<Dom> {
        type Rec<M: ElimMatcher> = M::SortWrap<Dom>;
    }
    /// `DefaultMotive` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Elim for intro::DefaultMotive<Dom> {
        type Rec<M: ElimMatcher> = M::DefaultMotive<Dom>;
    }
    /// `BelowLargeMatcher` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind = intro::Zenum>> Elim for intro::BelowLargeMatcher<Dom> {
        type Rec<M: ElimMatcher> = M::BelowLargeMatcher<Dom>;
    }
    /// `BRecMotive` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind = intro::Zenum>> Elim for intro::BRecMotive<Dom> {
        type Rec<M: ElimMatcher> = M::BRecMotive<Dom>;
    }
    /// `BRecMatcher` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind = intro::Zenum>> Elim for intro::BRecMatcher<Dom> {
        type Rec<M: ElimMatcher> = M::BRecMatcher<Dom>;
    }
    /// `BelowMotiveFamily` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind = intro::Zenum>,
        M: Expr<__DttExprKind = intro::Motive<Dom>>,
    > Elim for intro::BelowMotiveFamily<Dom, M>
    {
        type Rec<Mt: ElimMatcher> = Mt::BelowMotiveFamily<Dom, M>;
    }
    /// `BRecStepImpl` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind = intro::Zenum>,
        M: Expr<__DttExprKind = intro::Motive<Dom>>,
    > Elim for intro::BRecStepImpl<Dom, M>
    {
        type Rec<Mt: ElimMatcher> = Mt::BRecStepImpl<Dom, M>;
    }
    /// `BelowPairType` eliminates to its arm.
    impl Elim for intro::BelowPairType {
        type Rec<M: ElimMatcher> = M::BelowPairType;
    }
    /// `BelowPair` eliminates to its arm.
    impl Elim for intro::BelowPair {
        type Rec<M: ElimMatcher> = M::BelowPair;
    }
    /// `BelowEntry` eliminates to its arm.
    impl Elim for intro::BelowEntry {
        type Rec<M: ElimMatcher> = M::BelowEntry;
    }
}
