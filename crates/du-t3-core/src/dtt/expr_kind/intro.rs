//! The 30 relational syntactic expression-kind constructors (`Dtt::ExprKind::intro`).

use core::marker::PhantomData;

use super::formation::seal;
use super::*;
use crate::Expr;

/// The introduction judgement for `ExprKind`.
pub trait Intro: Dtt::Intro + InferType<Type = AsType> {}

/// Declare a 0-argument `ExprKind` constructor with its uniform sealed impls.
macro_rules! unit_kind {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        pub struct $name;
        impl seal::Sealed for $name {}
        impl Expr for $name {
            type __DttExprKind = ZenumCtor<AsType>;
        }
        impl HasEval for $name {
            type __NF = Self;
        }
        impl InferType for $name {
            type Type = AsType;
        }
        impl Intro for $name {}
    };
}

/// Declare a 1-argument relational `ExprKind` constructor with its uniform sealed impls.
macro_rules! unary_kind {
    ($(#[$meta:meta])* $name:ident [ $p:ident : $($bound:tt)+ ]) => {
        $(#[$meta])*
        pub struct $name<$p: $($bound)+>(PhantomData<fn() -> $p>);
        impl<$p: $($bound)+> seal::Sealed for $name<$p> {}
        impl<$p: $($bound)+> Expr for $name<$p> {
            type __DttExprKind = ZenumCtor<AsType>;
        }
        impl<$p: $($bound)+> HasEval for $name<$p> {
            type __NF = Self;
        }
        impl<$p: $($bound)+> InferType for $name<$p> {
            type Type = AsType;
        }
        impl<$p: $($bound)+> Intro for $name<$p> {}
    };
}

/// Declare a 2-argument relational `ExprKind` constructor with its uniform sealed impls.
macro_rules! binary_kind {
    (
        $(#[$meta:meta])*
        $name:ident [ $p1:ident : $($b1:tt)+ ] [ $p2:ident : $($b2:tt)+ ]
    ) => {
        $(#[$meta])*
        pub struct $name<$p1: $($b1)+, $p2: $($b2)+>(PhantomData<fn() -> ($p1, $p2)>);
        impl<$p1: $($b1)+, $p2: $($b2)+> seal::Sealed for $name<$p1, $p2> {}
        impl<$p1: $($b1)+, $p2: $($b2)+> Expr for $name<$p1, $p2> {
            type __DttExprKind = ZenumCtor<AsType>;
        }
        impl<$p1: $($b1)+, $p2: $($b2)+> HasEval for $name<$p1, $p2> {
            type __NF = Self;
        }
        impl<$p1: $($b1)+, $p2: $($b2)+> InferType for $name<$p1, $p2> {
            type Type = AsType;
        }
        impl<$p1: $($b1)+, $p2: $($b2)+> Intro for $name<$p1, $p2> {}
    };
}

unit_kind!(
    /// Kind tag for `zenum` type formers (`{Zenum}::AsType<...>`).
    Zenum
);
unary_kind!(
    /// Kind tag for canonical constructors of `zenum` type former `Of`.
    ZenumCtor[Of: Expr<__DttExprKind = Zenum>]
);
unit_kind!(
    /// Kind tag for `zstruct` type formers (`{Zstruct}::AsType<...>`).
    Zstruct
);
unary_kind!(
    /// Kind tag for canonical data carriers of `zstruct` type former `Of`.
    ZstructData[Of: Expr<__DttExprKind = Zstruct>]
);
unit_kind!(
    /// Kind tag for `decl zfn` Pi type formers (`{Sig}::AsType`).
    Pi
);
unary_kind!(
    /// Kind tag for canonical Pi attachment lambda carriers belonging to `Of`.
    PiLambda[Of: Expr<__DttExprKind = Pi>]
);
unit_kind!(
    /// Kind tag for clause-function term tokens (`{zfn}::AsTerm`).
    Zfn
);
unary_kind!(
    /// Kind tag for clause-function applications (`{Fn}<Args...>`).
    ZfnApp[Fn: Expr<__DttExprKind = Zfn>]
);
unary_kind!(
    /// Kind tag for Pi signature applications (`{Sig}::App<F, Args...>`).
    PiApp[Sig: Expr<__DttExprKind = Pi>]
);
unary_kind!(
    /// Kind tag for match motives belonging to domain type former `Dom`.
    Motive[Dom: Expr<__DttExprKind: IsDomainKind>]
);
binary_kind!(
    /// Kind tag for matchers belonging to domain `Dom` and motive `Of`.
    Matcher[Dom: Expr<__DttExprKind: IsDomainKind>][Of: Expr<__DttExprKind: IsMotiveKind<Dom>>]
);

/// Kind tag for match arm carriers belonging to `Matcher<Dom, M>` or `BRecStepImpl<Dom, M>`.
pub struct MatchArm<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
>(PhantomData<fn() -> (Dom, M, Of)>);
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> seal::Sealed for MatchArm<Dom, M, Of>
{
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> Expr for MatchArm<Dom, M, Of>
{
    type __DttExprKind = ZenumCtor<AsType>;
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> HasEval for MatchArm<Dom, M, Of>
{
    type __NF = Self;
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> InferType for MatchArm<Dom, M, Of>
{
    type Type = AsType;
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> Intro for MatchArm<Dom, M, Of>
{
}

unary_kind!(
    /// Kind tag for inline struct-literal carriers (`_struct_k::Carrier`) belonging to `Of`.
    StructCarrier[Of: Expr<__DttExprKind = Zstruct>]
);
unary_kind!(
    /// Kind tag for compute-block carriers (`_block_k::Block`) inside `In`.
    Block[In: Expr<__DttExprKind = Zfn>]
);
unary_kind!(
    /// Kind tag for nested match carriers (`_match_k::Match`) inside `In`.
    Match[In: Expr<__DttExprKind = Zfn>]
);
/// Kind tag for `RecStrategy::PiMotive` per-constructor arm step carriers
/// (`_match_0::Step_<Ctor>`), carrying domain `Dom`, motive `M`, and matcher `Of`.
pub struct PiMotiveStep<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
>(PhantomData<fn() -> (Dom, M, Of)>);
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> seal::Sealed for PiMotiveStep<Dom, M, Of>
{
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> Expr for PiMotiveStep<Dom, M, Of>
{
    type __DttExprKind = ZenumCtor<AsType>;
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> HasEval for PiMotiveStep<Dom, M, Of>
{
    type __NF = Self;
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> InferType for PiMotiveStep<Dom, M, Of>
{
    type Type = AsType;
}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind: IsMotiveKind<Dom>>,
    Of: Expr<__DttExprKind: IsMatcherKind<Dom, M>>,
> Intro for PiMotiveStep<Dom, M, Of>
{
}
binary_kind!(
    /// Kind tag for `RecStrategy::PiMotive` per-constructor lambda witnesses
    /// (`_match_0::Lam_<Ctor>`) implementing `Sig`'s `Interface` inside `Fn`.
    PiMotiveLam[Sig: Expr<__DttExprKind = Pi>][Fn: Expr<__DttExprKind = Zfn>]
);
unit_kind!(
    /// Kind tag for `_match_k::MatchAsType` motive type formers.
    MatchAsType
);
unit_kind!(
    /// Kind tag for `__du_t3_compute_<Fn>::TypeSort` type-returning sorts.
    TypeSort
);
unit_kind!(
    /// Kind tag for erased index argument slots on `AsType` inside `ZenumCtor`.
    IndexPlaceholder
);
binary_kind!(
    /// Kind tag for named typed holes (`?name`) inside function `In` and
    /// directly enclosed by carrier `Enclosing`.
    Hole[In: Expr<__DttExprKind = Zfn>][Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>]
);

unary_kind!(
    /// Kind tag for `elim::large::SortBump<...>` lifted universe sort formers of domain `Dom`.
    SortBump[Dom: Expr<__DttExprKind: IsDomainKind>]
);
unary_kind!(
    /// Kind tag for `elim::large::SortWrap<..., OutTy>` Tarski wrappers of domain `Dom`.
    SortWrap[Dom: Expr<__DttExprKind: IsDomainKind>]
);
unary_kind!(
    /// Kind tag for `elim::large::DefaultMotive<...>` constant large motives of domain `Dom`.
    DefaultMotive[Dom: Expr<__DttExprKind: IsDomainKind>]
);

unary_kind!(
    /// Kind tag for `below::BelowLargeMatcher<M>` course-of-values type matchers of `zenum` `Dom`.
    BelowLargeMatcher[Dom: Expr<__DttExprKind = Zenum>]
);
unary_kind!(
    /// Kind tag for `below::BRecMotive<M, ...>` pair motives of `zenum` `Dom`.
    BRecMotive[Dom: Expr<__DttExprKind = Zenum>]
);
unary_kind!(
    /// Kind tag for `below::BRecMatcher<F>` course-of-values matchers of `zenum` `Dom`.
    BRecMatcher[Dom: Expr<__DttExprKind = Zenum>]
);
binary_kind!(
    /// Kind tag for `_match_k::MotiveFam<...>` adapters implementing `below::MotiveFamily`.
    BelowMotiveFamily[Dom: Expr<__DttExprKind = Zenum>][M: Expr<__DttExprKind = Motive<Dom>>]
);
binary_kind!(
    /// Kind tag for `_match_k::StepImpl<...>` records implementing `below::BRecStep`.
    BRecStepImpl[Dom: Expr<__DttExprKind = Zenum>][M: Expr<__DttExprKind = Motive<Dom>>]
);

unit_kind!(
    /// Kind tag for kernel `Dtt::BelowPairType<A, B>` course-of-values pair type formers.
    BelowPairType
);
unit_kind!(
    /// Kind tag for kernel `Dtt::BelowPair<Fst, Snd>` course-of-values pairs.
    BelowPair
);
unit_kind!(
    /// Kind tag for kernel `Dtt::BelowEntry<SubTerm, Ans>` lookup tags.
    BelowEntry
);
