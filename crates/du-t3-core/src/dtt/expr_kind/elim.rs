//! Elimination position for `Dtt::ExprKind` (exhaustive 30-arm matcher and eliminator).

use super::intro;
use super::*;
use crate::Expr;

/// The motive family over `ExprKind` points.
pub trait Motive: Dtt::Motive {
    /// The motive's value at a point.
    type At<P: Elim>: Type;
}

/// The exhaustive match-arms record for all 30 `ExprKind` constructors.
pub trait Matcher: Dtt::Matcher {
    /// The matcher's motive.
    type ElimMotive: Motive;

    /// The `Zenum` arm.
    type Zenum: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Zenum>>>;
    /// The `ZenumCtor` arm.
    type ZenumCtor<Of: Expr<__DttExprKind = intro::Zenum>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::ZenumCtor<Of>>>,
    >;
    /// The `Zstruct` arm.
    type Zstruct: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Zstruct>>>;
    /// The `ZstructData` arm.
    type ZstructData<Of: Expr<__DttExprKind = intro::Zstruct>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::ZstructData<Of>>>,
    >;
    /// The `Pi` arm.
    type Pi: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Pi>>>;
    /// The `PiLambda` arm.
    type PiLambda<Of: Expr<__DttExprKind = intro::Pi>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::PiLambda<Of>>>,
    >;
    /// The `Zfn` arm.
    type Zfn: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Zfn>>>;
    /// The `ZfnApp` arm.
    type ZfnApp<Fn: Expr<__DttExprKind = intro::Zfn>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::ZfnApp<Fn>>>,
    >;
    /// The `PiApp` arm.
    type PiApp<Sig: Expr<__DttExprKind = intro::Pi>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::PiApp<Sig>>>,
    >;
    /// The `Motive` arm.
    type Motive<Dom: Expr<__DttExprKind: IsDomainKind>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Motive<Dom>>>,
    >;
    /// The `Matcher` arm.
    type Matcher<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        Of: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Matcher<Dom, Of>>>>;
    /// The `MatchArm` arm.
    type MatchArm<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
        Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::MatchArm<Dom, M, Of>>>>;
    /// The `StructCarrier` arm.
    type StructCarrier<Of: Expr<__DttExprKind = intro::Zstruct>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::StructCarrier<Of>>>,
    >;
    /// The `Block` arm.
    type Block<In: Expr<__DttExprKind = intro::Zfn>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Block<In>>>,
    >;
    /// The `Match` arm.
    type Match<In: Expr<__DttExprKind = intro::Zfn>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Match<In>>>,
    >;
    /// The `PiMotiveStep` arm.
    type PiMotiveStep<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
        Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::PiMotiveStep<Dom, M, Of>>>>;
    /// The `PiMotiveLam` arm.
    type PiMotiveLam<
        Sig: Expr<__DttExprKind = intro::Pi>,
        Fn: Expr<__DttExprKind = intro::Zfn>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::PiMotiveLam<Sig, Fn>>>>;
    /// The `MatchAsType` arm.
    type MatchAsType: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::MatchAsType>>>;
    /// The `TypeSort` arm.
    type TypeSort: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::TypeSort>>>;
    /// The `IndexPlaceholder` arm.
    type IndexPlaceholder: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::IndexPlaceholder>>,
    >;
    /// The `Hole` arm.
    type Hole<
        In: Expr<__DttExprKind = intro::Zfn>,
        Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::Hole<In, Enclosing>>>>;
    /// The `SortBump` arm.
    type SortBump<Dom: Expr<__DttExprKind: IsDomainKind>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::SortBump<Dom>>>,
    >;
    /// The `SortWrap` arm.
    type SortWrap<Dom: Expr<__DttExprKind: IsDomainKind>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::SortWrap<Dom>>>,
    >;
    /// The `DefaultMotive` arm.
    type DefaultMotive<Dom: Expr<__DttExprKind: IsDomainKind>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::DefaultMotive<Dom>>>,
    >;
    /// The `BelowLargeMatcher` arm.
    type BelowLargeMatcher<Dom: Expr<__DttExprKind = intro::Zenum>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BelowLargeMatcher<Dom>>>,
    >;
    /// The `BRecMotive` arm.
    type BRecMotive<Dom: Expr<__DttExprKind = intro::Zenum>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BRecMotive<Dom>>>,
    >;
    /// The `BRecMatcher` arm.
    type BRecMatcher<Dom: Expr<__DttExprKind = intro::Zenum>>: InferType<
        Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BRecMatcher<Dom>>>,
    >;
    /// The `BelowMotiveFamily` arm.
    type BelowMotiveFamily<
        Dom: Expr<__DttExprKind = intro::Zenum>,
        M: Expr<__DttExprKind = intro::Motive<Dom>>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BelowMotiveFamily<Dom, M>>>>;
    /// The `BRecStepImpl` arm.
    type BRecStepImpl<
        Dom: Expr<__DttExprKind = intro::Zenum>,
        M: Expr<__DttExprKind = intro::Motive<Dom>>,
    >: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BRecStepImpl<Dom, M>>>>;
    /// The `BelowPairType` arm.
    type BelowPairType: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BelowPairType>>>;
    /// The `BelowPair` arm.
    type BelowPair: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BelowPair>>>;
    /// The `BelowEntry` arm.
    type BelowEntry: InferType<Type: IsDefEq<<Self::ElimMotive as Motive>::At<intro::BelowEntry>>>;
}

/// The eliminator: every `ExprKind` point eliminates.
pub trait Elim: Intro + Dtt::Elim + Sized {
    /// The eliminator's recursion, checked at the motive's value on `Self`.
    type Rec<M: Matcher>: InferType<Type: IsDefEq<<M::ElimMotive as Motive>::At<Self>>>;
}
