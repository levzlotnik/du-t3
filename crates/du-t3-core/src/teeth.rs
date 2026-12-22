//! Kernel regression teeth: compile-time assertions and runtime sanity tests
//! pinning the judgement traits, the uniform `Unit` / `Void` MLTT domain
//! contracts, the 31-constructor relational `Dtt::ExprKind` (including
//! `IsDomainKind`, `IsMotiveKind`, `IsMatcherKind`, and `IsHoleEnclosingKind`),
//! and zero-collision projection of `Out` / `Kind` associated types.

use crate::prelude::*;

/// Sample open `zenum` type for testing `OfType` blanket discharge.
struct SampleType;
impl Expr for SampleType {
    type __DttExprKind = Dtt::ExprKind::Zenum;
}
impl HasEval for SampleType {
    type __NF = Self;
}
impl Type for SampleType {}

/// Sample term inhabiting `SampleType`.
struct SampleTerm;
impl Expr for SampleTerm {
    type __DttExprKind = Dtt::ExprKind::ZenumCtor<SampleType>;
}
impl HasEval for SampleTerm {
    type __NF = Self;
}
impl InferType for SampleTerm {
    type Type = SampleType;
}

/// Sample `Zstruct` type former for `Dtt::ExprKind` relational tests.
struct SampleZstruct;
impl Expr for SampleZstruct {
    type __DttExprKind = Dtt::ExprKind::Zstruct;
}
impl HasEval for SampleZstruct {
    type __NF = Self;
}
impl Type for SampleZstruct {}

/// Sample `Pi` type former for `Dtt::ExprKind` relational tests.
struct SamplePi;
impl Expr for SamplePi {
    type __DttExprKind = Dtt::ExprKind::Pi;
}
impl HasEval for SamplePi {
    type __NF = Self;
}
impl Type for SamplePi {}

/// Sample `Zfn` term token for `Dtt::ExprKind` relational tests.
struct SampleZfn;
impl Expr for SampleZfn {
    type __DttExprKind = Dtt::ExprKind::Zfn;
}
impl HasEval for SampleZfn {
    type __NF = Self;
}

/// Sample `Motive` over `SampleType` for `Dtt::ExprKind` relational tests.
struct SampleMotive;
impl Expr for SampleMotive {
    type __DttExprKind = Dtt::ExprKind::Motive<SampleType>;
}

/// Sample `Matcher` over `SampleType` and `SampleMotive`.
struct SampleMatcher;
impl Expr for SampleMatcher {
    type __DttExprKind = Dtt::ExprKind::Matcher<SampleType, SampleMotive>;
}

/// Sample `ZfnApp` over `SampleZfn` for `IsHoleEnclosingKind` & `Hole` tests.
struct SampleZfnApp;
impl Expr for SampleZfnApp {
    type __DttExprKind = Dtt::ExprKind::ZfnApp<SampleZfn>;
}

/// Sample `MatchArm` over `SampleMatcher` for `IsHoleEnclosingKind` tests.
struct SampleMatchArm;
impl Expr for SampleMatchArm {
    type __DttExprKind = Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher>;
}

/// Sample `Block` inside `SampleZfn` for `IsHoleEnclosingKind` tests.
struct SampleBlock;
impl Expr for SampleBlock {
    type __DttExprKind = Dtt::ExprKind::Block<SampleZfn>;
}

/// Sample `StructCarrier` over `SampleZstruct` for `IsHoleEnclosingKind` tests.
struct SampleStructCarrier;
impl Expr for SampleStructCarrier {
    type __DttExprKind = Dtt::ExprKind::StructCarrier<SampleZstruct>;
}

/// Constant motive targeting `SampleType` over `Unit`.
struct ConstSampleMotive;
impl Unit::Motive for ConstSampleMotive {
    type At<P: Unit::Elim> = SampleType;
}

/// Matcher eliminating `Unit::Tt` to `SampleTerm`.
struct ToSampleMatcher;
impl Unit::Matcher for ToSampleMatcher {
    type Motive = ConstSampleMotive;
    type Tt = SampleTerm;
}

/// Type former for distinct per-arm witnesses verifying `Dtt::ExprKind::conv`.
struct ArmTagType;
impl Expr for ArmTagType {
    type __DttExprKind = Dtt::ExprKind::Zenum;
}
impl HasEval for ArmTagType {
    type __NF = Self;
}
impl Type for ArmTagType {}

/// Distinct witness type per `Dtt::ExprKind` arm (`0..30`), so any swapped arm
/// in `Dtt::ExprKind::conv` fails `IsDefEq` at compile time.
struct ArmTag<const N: usize>;
impl<const N: usize> Expr for ArmTag<N> {
    type __DttExprKind = Dtt::ExprKind::ZenumCtor<ArmTagType>;
}
impl<const N: usize> HasEval for ArmTag<N> {
    type __NF = Self;
}
impl<const N: usize> InferType for ArmTag<N> {
    type Type = ArmTagType;
}

/// Constant motive targeting `ArmTagType` over `Dtt::ExprKind`.
struct ExprKindTagMotive;
impl Dtt::ExprKind::elim::Motive for ExprKindTagMotive {
    type At<P: Dtt::ExprKind::Elim> = ArmTagType;
}

/// Exhaustive 31-arm matcher assigning each `Dtt::ExprKind` constructor a
/// distinct `ArmTag<N>` witness.
struct ExprKindTagMatcher;
impl Dtt::ExprKind::elim::Matcher for ExprKindTagMatcher {
    type ElimMotive = ExprKindTagMotive;

    type Zenum = ArmTag<0>;
    type ZenumCtor<Of: Expr<__DttExprKind = Dtt::ExprKind::Zenum>> = ArmTag<1>;
    type Zstruct = ArmTag<2>;
    type ZstructData<Of: Expr<__DttExprKind = Dtt::ExprKind::Zstruct>> = ArmTag<3>;
    type Pi = ArmTag<4>;
    type PiLambda<Of: Expr<__DttExprKind = Dtt::ExprKind::Pi>> = ArmTag<5>;
    type Zfn = ArmTag<6>;
    type ZfnApp<Fn: Expr<__DttExprKind = Dtt::ExprKind::Zfn>> = ArmTag<7>;
    type PiApp<Sig: Expr<__DttExprKind = Dtt::ExprKind::Pi>> = ArmTag<8>;
    type PiAdapter<
        Sig: Expr<__DttExprKind = Dtt::ExprKind::Pi>,
        Fn: Expr<__DttExprKind = Dtt::ExprKind::Zfn>,
    > = ArmTag<9>;
    type Motive<Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>> = ArmTag<10>;
    type Matcher<
        Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>,
        Of: Expr<__DttExprKind: Dtt::ExprKind::IsMotiveKind<Dom>>,
    > = ArmTag<11>;
    type MatchArm<
        Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>,
        M: Expr<__DttExprKind: Dtt::ExprKind::IsMotiveKind<Dom>>,
        Of: Expr<__DttExprKind: Dtt::ExprKind::IsMatcherKind<Dom, M>>,
    > = ArmTag<12>;
    type StructCarrier<Of: Expr<__DttExprKind = Dtt::ExprKind::Zstruct>> = ArmTag<13>;
    type Block<In: Expr<__DttExprKind = Dtt::ExprKind::Zfn>> = ArmTag<14>;
    type Match<In: Expr<__DttExprKind = Dtt::ExprKind::Zfn>> = ArmTag<28>;
    type PiMotiveStep<
        Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>,
        M: Expr<__DttExprKind: Dtt::ExprKind::IsMotiveKind<Dom>>,
        Of: Expr<__DttExprKind: Dtt::ExprKind::IsMatcherKind<Dom, M>>,
    > = ArmTag<29>;
    type PiMotiveLam<
        Sig: Expr<__DttExprKind = Dtt::ExprKind::Pi>,
        Fn: Expr<__DttExprKind = Dtt::ExprKind::Zfn>,
    > = ArmTag<30>;
    type InternalType = ArmTag<15>;
    type Hole<
        In: Expr<__DttExprKind = Dtt::ExprKind::Zfn>,
        Enclosing: Expr<__DttExprKind: Dtt::ExprKind::IsHoleEnclosingKind>,
    > = ArmTag<16>;
    type SortBump<Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>> = ArmTag<17>;
    type SortWrap<Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>> = ArmTag<18>;
    type DefaultMotive<Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>> = ArmTag<19>;
    type BelowLargeMatcher<Dom: Expr<__DttExprKind = Dtt::ExprKind::Zenum>> = ArmTag<20>;
    type BRecMotive<Dom: Expr<__DttExprKind = Dtt::ExprKind::Zenum>> = ArmTag<21>;
    type BRecMatcher<Dom: Expr<__DttExprKind = Dtt::ExprKind::Zenum>> = ArmTag<22>;
    type BelowMotiveFamily<
        Dom: Expr<__DttExprKind = Dtt::ExprKind::Zenum>,
        M: Expr<__DttExprKind = Dtt::ExprKind::Motive<Dom>>,
    > = ArmTag<23>;
    type BRecStepImpl<
        Dom: Expr<__DttExprKind = Dtt::ExprKind::Zenum>,
        M: Expr<__DttExprKind = Dtt::ExprKind::Motive<Dom>>,
    > = ArmTag<24>;
    type BelowPairType = ArmTag<25>;
    type BelowPair = ArmTag<26>;
    type BelowEntry = ArmTag<27>;
}

/// Domain carrying both `type Out` and `type Kind` on `Value` (plus `NormalForm`
/// supertrait) to prove zero ambiguity against `Expr::__DttExprKind` and
/// `NormalForm::__NF`.
mod collision_free {
    use super::*;

    /// Type former of the collision-free probe domain.
    pub struct AsType;
    impl Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zstruct;
    }
    impl HasEval for AsType {
        type __NF = Self;
    }
    impl Type for AsType {}

    /// Value judgement with associated types literally named `Out` and `Kind`.
    pub trait Value: OfType<AsType> + NormalForm {
        /// Associated type named `Out` (must not collide with `NormalForm::__NF`).
        type Out: Unit::Value;
        /// Associated type named `Kind` (must not collide with `Expr::__DttExprKind`).
        type Kind: Dtt::ExprKind::Value;
    }

    /// Concrete point inhabiting `collision_free::Value`.
    pub struct Point;
    impl Expr for Point {
        type __DttExprKind = Dtt::ExprKind::ZstructData<AsType>;
    }
    impl HasEval for Point {
        type __NF = Self;
    }
    impl InferType for Point {
        type Type = AsType;
    }
    impl Value for Point {
        type Out = Unit::Tt;
        type Kind = Dtt::ExprKind::Zstruct;
    }

    /// Generic projection of `X::Out` and `X::Kind` without trait qualification.
    pub fn project_unqualified<X: Value>()
    where
        X::Out: Unit::Value,
        X::Kind: Dtt::ExprKind::Value,
    {
        type _Out<T: Value> = T::Out;
        type _Kind<T: Value> = T::Kind;
        let _ = (core::mem::size_of::<_Out<X>>(), core::mem::size_of::<_Kind<X>>());
    }
}

/// `Unit::AsType` is a `Type`.
fn unit_is_type()
where
    Unit::AsType: Type,
{
}

/// `Unit::Tt` satisfies the full MLTT value/canonical judgement and checks
/// against `Unit::AsType`.
fn tt_checks()
where
    Unit::Tt: Unit::Canonical + Unit::Term + Unit::Value + OfType<Unit::AsType>,
{
}

/// The `OfType` blanket discharges from `InferType` alone.
fn sample_checks()
where
    SampleTerm: OfType<SampleType>,
{
}

/// `Unit::Elim` converts `Unit::Tt` definitionally to the matcher's `Tt` arm.
fn unit_elim_beta()
where
    <Unit::Tt as Unit::Elim>::Rec<ToSampleMatcher>: IsDefEq<SampleTerm>,
{
}

/// `IsDefEq` is reflexive for any abstract evaluable type `T` and exposes
/// `<L as NormalForm>::__NF == Eval<R>` whenever `L: IsDefEq<R>`.
fn assert_eq_abstract<T: NormalForm>() {
    fn check<L: NormalForm, R: NormalForm>()
    where
        L: IsDefEq<R>,
    {
    }
    check::<T, T>();
}

/// Concrete instantiation of `assert_eq_abstract`.
fn assert_eq_call() {
    assert_eq_abstract::<Unit::Tt>();
    assert_eq_abstract::<SampleTerm>();
}

/// Non-vacuous witness that `Void::AsType` is a `Type`, `Void::Absurd<T, V>`
/// checks at any target type `T: Type` for any `V: Void::Value`, and
/// `Void::AbsurdMotive` / `Void::AbsurdMatcher` carry exact relational kinds.
fn assert_void_checks_compiles() {
    trait VoidCheck {
        type AbsurdChecked<T: Type, V: Void::Value>: OfType<T>;
        type MotiveChecked<T: Type>: Expr<__DttExprKind = Dtt::ExprKind::Motive<Void::AsType>>;
        type MatcherChecked<T: Type>: Expr<
            __DttExprKind = Dtt::ExprKind::Matcher<Void::AsType, Void::AbsurdMotive<T>>,
        >;
    }
    impl VoidCheck for () {
        type AbsurdChecked<T: Type, V: Void::Value> = Void::Absurd<T, V>;
        type MotiveChecked<T: Type> = Void::AbsurdMotive<T>;
        type MatcherChecked<T: Type> = Void::AbsurdMatcher<T>;
    }
    fn require<W: VoidCheck>()
    where
        Void::AsType: Type + Expr<__DttExprKind = Dtt::ExprKind::Zenum>,
    {
    }
    require::<()>();
}

/// `IsDomainKind` is implemented for `Zenum`, `Zstruct`, and `Pi`.
fn domain_kinds_check()
where
    Dtt::ExprKind::Zenum: Dtt::ExprKind::IsDomainKind,
    Dtt::ExprKind::Zstruct: Dtt::ExprKind::IsDomainKind,
    Dtt::ExprKind::Pi: Dtt::ExprKind::IsDomainKind,
    Dtt::ExprKind::Motive<SampleType>: Dtt::ExprKind::Value,
    Dtt::ExprKind::Motive<SampleZstruct>: Dtt::ExprKind::Value,
    Dtt::ExprKind::Motive<SamplePi>: Dtt::ExprKind::Value,
{
}

/// `IsHoleEnclosingKind` is implemented for all eight enclosing carrier kinds.
fn hole_enclosing_kinds_check()
where
    Dtt::ExprKind::ZfnApp<SampleZfn>: Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher>:
        Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::Matcher<SampleType, SampleMotive>: Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::BRecStepImpl<SampleType, SampleMotive>:
        Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::Block<SampleZfn>: Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::Match<SampleZfn>: Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::PiMotiveStep<SampleType, SampleMotive, SampleMatcher>:
        Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::StructCarrier<SampleZstruct>: Dtt::ExprKind::IsHoleEnclosingKind,
    Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp>: Dtt::ExprKind::Value,
    Dtt::ExprKind::Hole<SampleZfn, SampleMatchArm>: Dtt::ExprKind::Value,
    Dtt::ExprKind::Hole<SampleZfn, SampleMatcher>: Dtt::ExprKind::Value,
    Dtt::ExprKind::Hole<SampleZfn, SampleBlock>: Dtt::ExprKind::Value,
    Dtt::ExprKind::Hole<SampleZfn, SampleStructCarrier>: Dtt::ExprKind::Value,
{
}

/// Every one of the 31 relational `Dtt::ExprKind` constructors satisfies
/// `Dtt::ExprKind::Canonical` / `Value`, checks against `Dtt::ExprKind::AsType`,
/// carries `ZenumCtor<Dtt::ExprKind::AsType>`, and eliminates through
/// `Dtt::ExprKind::conv` to its exact own arm in `ExprKindTagMatcher`.
fn expr_kind_all_31_and_conv()
where
    Dtt::ExprKind::AsType: Type + Expr<__DttExprKind = Dtt::ExprKind::Zenum>,
    Dtt::ExprKind::Zenum: Dtt::ExprKind::Canonical
        + Dtt::ExprKind::Value
        + Expr<__DttExprKind = Dtt::ExprKind::ZenumCtor<Dtt::ExprKind::AsType>>,
    Dtt::ExprKind::ZenumCtor<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Zstruct: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::ZstructData<SampleZstruct>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Pi: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::PiLambda<SamplePi>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Zfn: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::ZfnApp<SampleZfn>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::PiApp<SamplePi>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::PiAdapter<SamplePi, SampleZfn>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Motive<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Matcher<SampleType, SampleMotive>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher>:
        Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::StructCarrier<SampleZstruct>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Block<SampleZfn>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Match<SampleZfn>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::PiMotiveStep<SampleType, SampleMotive, SampleMatcher>:
        Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::PiMotiveLam<SamplePi, SampleZfn>:
        Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::InternalType: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::SortBump<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::SortWrap<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::DefaultMotive<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BelowLargeMatcher<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BRecMotive<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BRecMatcher<SampleType>: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BelowMotiveFamily<SampleType, SampleMotive>:
        Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BRecStepImpl<SampleType, SampleMotive>:
        Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BelowPairType: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BelowPair: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    Dtt::ExprKind::BelowEntry: Dtt::ExprKind::Canonical + Dtt::ExprKind::Value,
    <Dtt::ExprKind::Zenum as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>: IsDefEq<ArmTag<0>>,
    <Dtt::ExprKind::ZenumCtor<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<1>>,
    <Dtt::ExprKind::Zstruct as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>: IsDefEq<ArmTag<2>>,
    <Dtt::ExprKind::ZstructData<SampleZstruct> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<3>>,
    <Dtt::ExprKind::Pi as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>: IsDefEq<ArmTag<4>>,
    <Dtt::ExprKind::PiLambda<SamplePi> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<5>>,
    <Dtt::ExprKind::Zfn as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>: IsDefEq<ArmTag<6>>,
    <Dtt::ExprKind::ZfnApp<SampleZfn> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<7>>,
    <Dtt::ExprKind::PiApp<SamplePi> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<8>>,
    <Dtt::ExprKind::PiAdapter<SamplePi, SampleZfn> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<9>>,
    <Dtt::ExprKind::Motive<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<10>>,
    <Dtt::ExprKind::Matcher<SampleType, SampleMotive> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<11>>,
    <Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<12>>,
    <Dtt::ExprKind::StructCarrier<SampleZstruct> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<13>>,
    <Dtt::ExprKind::Block<SampleZfn> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<14>>,
    <Dtt::ExprKind::Match<SampleZfn> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<28>>,
    <Dtt::ExprKind::PiMotiveStep<SampleType, SampleMotive, SampleMatcher> as
        Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>: IsDefEq<ArmTag<29>>,
    <Dtt::ExprKind::PiMotiveLam<SamplePi, SampleZfn> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<30>>,
    <Dtt::ExprKind::InternalType as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<15>>,
    <Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<16>>,
    <Dtt::ExprKind::SortBump<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<17>>,
    <Dtt::ExprKind::SortWrap<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<18>>,
    <Dtt::ExprKind::DefaultMotive<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<19>>,
    <Dtt::ExprKind::BelowLargeMatcher<SampleType> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<20>>,
    <Dtt::ExprKind::BRecMotive<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<21>>,
    <Dtt::ExprKind::BRecMatcher<SampleType> as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<22>>,
    <Dtt::ExprKind::BelowMotiveFamily<SampleType, SampleMotive> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<23>>,
    <Dtt::ExprKind::BRecStepImpl<SampleType, SampleMotive> as Dtt::ExprKind::Elim>::Rec<
        ExprKindTagMatcher,
    >: IsDefEq<ArmTag<24>>,
    <Dtt::ExprKind::BelowPairType as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<25>>,
    <Dtt::ExprKind::BelowPair as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<26>>,
    <Dtt::ExprKind::BelowEntry as Dtt::ExprKind::Elim>::Rec<ExprKindTagMatcher>:
        IsDefEq<ArmTag<27>>,
{
}

/// `X::Out` and `X::Kind` project on a domain's `Value` with zero ambiguity
/// against `NormalForm::__NF` and `Expr::__DttExprKind`.
fn out_and_kind_project_unambiguously()
where
    <collision_free::Point as collision_free::Value>::Out: IsDefEq<Unit::Tt>,
    <collision_free::Point as collision_free::Value>::Kind: IsDefEq<Dtt::ExprKind::Zstruct>,
{
    collision_free::project_unqualified::<collision_free::Point>();
}

#[test]
fn kernel_compile_time_teeth_run() {
    unit_is_type();
    tt_checks();
    sample_checks();
    unit_elim_beta();
    assert_eq_call();
    domain_kinds_check();
    hole_enclosing_kinds_check();
    expr_kind_all_31_and_conv();
    out_and_kind_project_unambiguously();
    assert_void_checks_compiles();
}

#[test]
fn unit_markers_are_zero_sized_and_instantiable() {
    assert_eq!(core::mem::size_of::<Unit::AsType>(), 0);
    assert_eq!(core::mem::size_of::<Unit::Tt>(), 0);
    assert_eq!(core::mem::size_of::<Void::AsType>(), 0);
    let (_ty, _tt, _v) = (Unit::AsType, Unit::Tt, Void::AsType);
}

#[test]
fn expr_kind_all_31_constructors_are_zero_sized() {
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::AsType>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Zenum>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::ZenumCtor<SampleType>>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Zstruct>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::ZstructData<SampleZstruct>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Pi>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::PiLambda<SamplePi>>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Zfn>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::ZfnApp<SampleZfn>>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::PiApp<SamplePi>>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::PiAdapter<SamplePi, SampleZfn>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Motive<SampleType>>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::Matcher<SampleType, SampleMotive>>(),
        0
    );
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher>>(),
        0
    );
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::StructCarrier<SampleZstruct>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Block<SampleZfn>>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::Match<SampleZfn>>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::PiMotiveStep<SampleType, SampleMotive, SampleMatcher>>(),
        0
    );
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::PiMotiveLam<SamplePi, SampleZfn>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::InternalType>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::SortBump<SampleType>>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::SortWrap<SampleType>>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::DefaultMotive<SampleType>>(),
        0
    );
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::BelowLargeMatcher<SampleType>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::BRecMotive<SampleType>>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::BRecMatcher<SampleType>>(), 0);
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::BelowMotiveFamily<SampleType, SampleMotive>>(),
        0
    );
    assert_eq!(
        core::mem::size_of::<Dtt::ExprKind::BRecStepImpl<SampleType, SampleMotive>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::BelowPairType>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::BelowPair>(), 0);
    assert_eq!(core::mem::size_of::<Dtt::ExprKind::BelowEntry>(), 0);
}

#[test]
fn prelude_reexports_all_judgements() {
    fn check_unit<T: Type, X: OfType<T> + NormalForm>() {
        fn check_defeq<L: NormalForm, R: NormalForm>()
        where
            L: IsDefEq<R>,
        {
        }
        check_defeq::<X, X>();
    }
    check_unit::<Unit::AsType, Unit::Tt>();
    check_unit::<Dtt::ExprKind::AsType, Dtt::ExprKind::Zenum>();
    check_unit::<Dtt::ExprKind::AsType, Dtt::ExprKind::PiAdapter<SamplePi, SampleZfn>>();
    collision_free::project_unqualified::<collision_free::Point>();
}

/// `Dtt::BelowPair*` primitives live purely in the syntactic `Expr` column and
/// project `Fst` / `Snd` without requiring `NormalForm` on their payloads, and
/// `Unit::elim::large` decodes `SortWrap<OutTy>` cleanly into `Type`.
fn below_primitives_check() {
    /// Non-normalizable syntactic terms proving `BelowPair` needs zero `NormalForm` bounds.
    struct UnreducedA;
    impl Expr for UnreducedA {
        type __DttExprKind = Dtt::ExprKind::InternalType;
    }
    impl InferType for UnreducedA {
        type Type = Unit::AsType;
    }
    struct UnreducedB;
    impl Expr for UnreducedB {
        type __DttExprKind = Dtt::ExprKind::InternalType;
    }
    impl InferType for UnreducedB {
        type Type = Void::AsType;
    }

    struct UnitLargeMatcher;
    impl Unit::elim::large::Matcher for UnitLargeMatcher {
        type Motive = Unit::elim::large::DefaultMotive;
        type Tt = Unit::elim::large::SortWrap<Void::AsType>;
    }

    fn require_type<T: Type>() {}
    fn require_infer<T: Type, X: InferType<Type: IsDefEq<T>>>() {}
    trait TypeEq<Rhs> {}
    impl<T> TypeEq<T> for T {}
    fn require_same<A: TypeEq<B>, B>() {}

    require_type::<Dtt::BelowPairType<Unit::AsType, Void::AsType>>();
    require_infer::<
        Dtt::BelowPairType<Unit::AsType, Void::AsType>,
        Dtt::BelowPair<UnreducedA, UnreducedB>,
    >();
    require_same::<
        <Dtt::BelowPair<UnreducedA, UnreducedB> as Dtt::BelowPairProj>::Fst,
        UnreducedA,
    >();
    require_same::<
        <Dtt::BelowPair<UnreducedA, UnreducedB> as Dtt::BelowPairProj>::Snd,
        UnreducedB,
    >();
    require_same::<
        <<Unit::Tt as Unit::elim::large::Elim>::Rec<UnitLargeMatcher> as Unit::elim::large::LargeInfer<
            Unit::elim::large::SortBump,
        >>::__DttUnwrap,
        Void::AsType,
    >();
}

#[test]
fn below_primitives_zero_sized_and_project() {
    below_primitives_check();
    assert_eq!(
        core::mem::size_of::<Dtt::BelowPairType<Unit::AsType, Void::AsType>>(),
        0
    );
    assert_eq!(
        core::mem::size_of::<Dtt::BelowPair<SampleTerm, Unit::Tt>>(),
        0
    );
    assert_eq!(core::mem::size_of::<Unit::elim::large::SortBump>(), 0);
    assert_eq!(
        core::mem::size_of::<Unit::elim::large::SortWrap<Void::AsType>>(),
        0
    );
}
