//! Kernel regression teeth: compile-time assertions and runtime sanity tests
//! pinning the judgement traits, the uniform `Unit` / `Void` domain contracts,
//! the 17-constructor relational `Dtt::ExprKind` (including `IsDomainKind`),
//! and zero-collision projection of `Out` / `Kind` associated types.

#![allow(dead_code, unused_variables, unused_imports)]

use crate::prelude::*;

/// Sample open `zenum` type for testing `TypeCheck` blanket discharge.
struct SampleType;
impl Expr for SampleType {
    type __DttExprKind = Dtt::ExprKind::Zenum;
}
impl Eval for SampleType {
    type __DttEvalOut = Self;
}
impl Type for SampleType {}

/// Sample term inhabiting `SampleType`.
struct SampleTerm;
impl Expr for SampleTerm {
    type __DttExprKind = Dtt::ExprKind::ZenumCtor<SampleType>;
}
impl Eval for SampleTerm {
    type __DttEvalOut = Self;
}
impl InferType for SampleTerm {
    type Type = SampleType;
}

/// Sample `Zstruct` type former for `Dtt::ExprKind` relational tests.
struct SampleZstruct;
impl Expr for SampleZstruct {
    type __DttExprKind = Dtt::ExprKind::Zstruct;
}
impl Eval for SampleZstruct {
    type __DttEvalOut = Self;
}
impl Type for SampleZstruct {}

/// Sample `Pi` type former for `Dtt::ExprKind` relational tests.
struct SamplePi;
impl Expr for SamplePi {
    type __DttExprKind = Dtt::ExprKind::Pi;
}
impl Eval for SamplePi {
    type __DttEvalOut = Self;
}
impl Type for SamplePi {}

/// Sample `Zfn` term token for `Dtt::ExprKind` relational tests.
struct SampleZfn;
impl Expr for SampleZfn {
    type __DttExprKind = Dtt::ExprKind::Zfn;
}
impl Eval for SampleZfn {
    type __DttEvalOut = Self;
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
    type At<P: Unit::HasElim> = SampleType;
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
impl Eval for ArmTagType {
    type __DttEvalOut = Self;
}
impl Type for ArmTagType {}

/// Distinct witness type per `Dtt::ExprKind` arm (`0..17`), so any swapped arm
/// in `Dtt::ExprKind::conv` fails `IsDefEq` at compile time.
struct ArmTag<const N: usize>;
impl<const N: usize> Expr for ArmTag<N> {
    type __DttExprKind = Dtt::ExprKind::ZenumCtor<ArmTagType>;
}
impl<const N: usize> Eval for ArmTag<N> {
    type __DttEvalOut = Self;
}
impl<const N: usize> InferType for ArmTag<N> {
    type Type = ArmTagType;
}

/// Constant motive targeting `ArmTagType` over `Dtt::ExprKind`.
struct ExprKindTagMotive;
impl Dtt::ExprKind::elim::Motive for ExprKindTagMotive {
    type At<P: Dtt::ExprKind::HasElim> = ArmTagType;
}

/// Exhaustive 17-arm matcher assigning each `Dtt::ExprKind` constructor a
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
        Of: Expr<__DttExprKind = Dtt::ExprKind::Motive<Dom>>,
    > = ArmTag<11>;
    type MatchArm<
        Dom: Expr<__DttExprKind: Dtt::ExprKind::IsDomainKind>,
        M: Expr<__DttExprKind = Dtt::ExprKind::Motive<Dom>>,
        Of: Expr<__DttExprKind = Dtt::ExprKind::Matcher<Dom, M>>,
    > = ArmTag<12>;
    type StructCarrier<Of: Expr<__DttExprKind = Dtt::ExprKind::Zstruct>> = ArmTag<13>;
    type Block<In: Expr<__DttExprKind = Dtt::ExprKind::Zfn>> = ArmTag<14>;
    type InternalType = ArmTag<15>;
    type Hole<
        In: Expr<__DttExprKind = Dtt::ExprKind::Zfn>,
        Enclosing: Expr<__DttExprKind: Dtt::ExprKind::IsHoleEnclosingKind>,
    > = ArmTag<16>;
}

/// Domain carrying both `type Out` and `type Kind` on `AsTrait` (plus `Eval`
/// supertrait) to prove zero ambiguity against `Expr::__DttExprKind` and
/// `Eval::__DttEvalOut`.
mod collision_free {
    use super::*;

    /// Type former of the collision-free probe domain.
    pub struct AsType;
    impl Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zstruct;
    }
    impl Eval for AsType {
        type __DttEvalOut = Self;
    }
    impl Type for AsType {}

    /// Point judgement with associated types literally named `Out` and `Kind`.
    pub trait AsTrait: TypeCheck<AsType> + Eval {
        /// Associated type named `Out` (must not collide with `Eval::__DttEvalOut`).
        type Out: Unit::AsTrait;
        /// Associated type named `Kind` (must not collide with `Expr::__DttExprKind`).
        type Kind: Dtt::ExprKind::AsTrait;
    }

    /// Concrete point inhabiting `collision_free::AsTrait`.
    pub struct Point;
    impl Expr for Point {
        type __DttExprKind = Dtt::ExprKind::ZstructData<AsType>;
    }
    impl Eval for Point {
        type __DttEvalOut = Self;
    }
    impl InferType for Point {
        type Type = AsType;
    }
    impl AsTrait for Point {
        type Out = Unit::Tt;
        type Kind = Dtt::ExprKind::Zstruct;
    }

    /// Generic projection of `X::Out` and `X::Kind` without trait qualification.
    pub fn project_unqualified<X: AsTrait>()
    where
        X::Out: Unit::AsTrait,
        X::Kind: Dtt::ExprKind::AsTrait,
    {
        type _Out<T: AsTrait> = T::Out;
        type _Kind<T: AsTrait> = T::Kind;
    }
}

const _: () = {
    /// `Unit::AsType` is a `Type`.
    fn unit_is_type()
    where
        Unit::AsType: Type,
    {
    }

    /// `Unit::Tt` satisfies the full point judgement `Unit::AsTrait` and
    /// checks against `Unit::AsType`.
    fn tt_checks()
    where
        Unit::Tt: Unit::AsTrait + TypeCheck<Unit::AsType>,
    {
    }

    /// The `TypeCheck` blanket discharges from `InferType` alone.
    fn sample_checks()
    where
        SampleTerm: TypeCheck<SampleType>,
    {
    }

    /// `Unit::HasElim` converts `Unit::Tt` definitionally to the matcher's
    /// `Tt` arm.
    fn unit_elim_beta()
    where
        <Unit::Tt as Unit::HasElim>::Elim<ToSampleMatcher>: IsDefEq<SampleTerm>,
    {
    }

    /// `IsDefEq` is reflexive for any abstract evaluable type `T` and exposes
    /// `<L as Eval>::__DttEvalOut == <R as Eval>::__DttEvalOut` whenever
    /// `L: IsDefEq<R>`.
    fn assert_eq_abstract<T: Eval>() {
        fn check<L: Eval, R: Eval>()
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

    /// `Void::AsType` is a `Type`, `Void::Absurd<T, V>` checks at any target
    /// type `T: Type` for any `V: Void::AsTrait`, and `Void::AbsurdMotive` /
    /// `Void::AbsurdMatcher` carry exact relational kinds.
    fn void_checks<T: Type, V: Void::AsTrait>()
    where
        Void::AsType: Type + Expr<__DttExprKind = Dtt::ExprKind::Zenum>,
        Void::Absurd<T, V>: TypeCheck<T>,
        Void::AbsurdMotive<T>: Expr<__DttExprKind = Dtt::ExprKind::Motive<Void::AsType>>,
        Void::AbsurdMatcher<T>:
            Expr<__DttExprKind = Dtt::ExprKind::Matcher<Void::AsType, Void::AbsurdMotive<T>>>,
    {
    }

    /// `IsDomainKind` is implemented for `Zenum`, `Zstruct`, and `Pi`.
    fn domain_kinds_check()
    where
        Dtt::ExprKind::Zenum: Dtt::ExprKind::IsDomainKind,
        Dtt::ExprKind::Zstruct: Dtt::ExprKind::IsDomainKind,
        Dtt::ExprKind::Pi: Dtt::ExprKind::IsDomainKind,
        Dtt::ExprKind::Motive<SampleType>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Motive<SampleZstruct>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Motive<SamplePi>: Dtt::ExprKind::AsTrait,
    {
    }

    /// `IsHoleEnclosingKind` is implemented for all five enclosing carrier kinds.
    fn hole_enclosing_kinds_check()
    where
        Dtt::ExprKind::ZfnApp<SampleZfn>: Dtt::ExprKind::IsHoleEnclosingKind,
        Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher>:
            Dtt::ExprKind::IsHoleEnclosingKind,
        Dtt::ExprKind::Matcher<SampleType, SampleMotive>: Dtt::ExprKind::IsHoleEnclosingKind,
        Dtt::ExprKind::Block<SampleZfn>: Dtt::ExprKind::IsHoleEnclosingKind,
        Dtt::ExprKind::StructCarrier<SampleZstruct>: Dtt::ExprKind::IsHoleEnclosingKind,
        Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Hole<SampleZfn, SampleMatchArm>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Hole<SampleZfn, SampleMatcher>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Hole<SampleZfn, SampleBlock>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Hole<SampleZfn, SampleStructCarrier>: Dtt::ExprKind::AsTrait,
    {
    }

    /// Every one of the 17 relational `Dtt::ExprKind` constructors satisfies
    /// `Dtt::ExprKind::AsTrait`, checks against `Dtt::ExprKind::AsType`,
    /// carries `ZenumCtor<Dtt::ExprKind::AsType>`, and eliminates through
    /// `Dtt::ExprKind::conv` to its exact own arm in `ExprKindTagMatcher`.
    fn expr_kind_all_17_and_conv()
    where
        Dtt::ExprKind::AsType: Type + Expr<__DttExprKind = Dtt::ExprKind::Zenum>,
        Dtt::ExprKind::Zenum: Dtt::ExprKind::AsTrait
            + Expr<__DttExprKind = Dtt::ExprKind::ZenumCtor<Dtt::ExprKind::AsType>>,
        Dtt::ExprKind::ZenumCtor<SampleType>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Zstruct: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::ZstructData<SampleZstruct>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Pi: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::PiLambda<SamplePi>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Zfn: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::ZfnApp<SampleZfn>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::PiApp<SamplePi>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::PiAdapter<SamplePi, SampleZfn>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Motive<SampleType>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Matcher<SampleType, SampleMotive>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::StructCarrier<SampleZstruct>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Block<SampleZfn>: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::InternalType: Dtt::ExprKind::AsTrait,
        Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp>: Dtt::ExprKind::AsTrait,
        <Dtt::ExprKind::Zenum as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<0>>,
        <Dtt::ExprKind::ZenumCtor<SampleType> as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<1>>,
        <Dtt::ExprKind::Zstruct as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<2>>,
        <Dtt::ExprKind::ZstructData<SampleZstruct> as Dtt::ExprKind::HasElim>::Elim<
            ExprKindTagMatcher,
        >: IsDefEq<ArmTag<3>>,
        <Dtt::ExprKind::Pi as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>: IsDefEq<ArmTag<4>>,
        <Dtt::ExprKind::PiLambda<SamplePi> as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<5>>,
        <Dtt::ExprKind::Zfn as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<6>>,
        <Dtt::ExprKind::ZfnApp<SampleZfn> as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<7>>,
        <Dtt::ExprKind::PiApp<SamplePi> as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<8>>,
        <Dtt::ExprKind::PiAdapter<SamplePi, SampleZfn> as Dtt::ExprKind::HasElim>::Elim<
            ExprKindTagMatcher,
        >: IsDefEq<ArmTag<9>>,
        <Dtt::ExprKind::Motive<SampleType> as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<10>>,
        <Dtt::ExprKind::Matcher<SampleType, SampleMotive> as Dtt::ExprKind::HasElim>::Elim<
            ExprKindTagMatcher,
        >: IsDefEq<ArmTag<11>>,
        <Dtt::ExprKind::MatchArm<SampleType, SampleMotive, SampleMatcher> as Dtt::ExprKind::HasElim>::Elim<
            ExprKindTagMatcher,
        >: IsDefEq<ArmTag<12>>,
        <Dtt::ExprKind::StructCarrier<SampleZstruct> as Dtt::ExprKind::HasElim>::Elim<
            ExprKindTagMatcher,
        >: IsDefEq<ArmTag<13>>,
        <Dtt::ExprKind::Block<SampleZfn> as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<14>>,
        <Dtt::ExprKind::InternalType as Dtt::ExprKind::HasElim>::Elim<ExprKindTagMatcher>:
            IsDefEq<ArmTag<15>>,
        <Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp> as Dtt::ExprKind::HasElim>::Elim<
            ExprKindTagMatcher,
        >: IsDefEq<ArmTag<16>>,
    {
    }

    /// `X::Out` and `X::Kind` project on a domain's `AsTrait` with zero
    /// ambiguity against `Eval::__DttEvalOut` and `Expr::__DttExprKind`.
    fn out_and_kind_project_unambiguously()
    where
        <collision_free::Point as collision_free::AsTrait>::Out: IsDefEq<Unit::Tt>,
        <collision_free::Point as collision_free::AsTrait>::Kind: IsDefEq<Dtt::ExprKind::Zstruct>,
    {
        collision_free::project_unqualified::<collision_free::Point>();
    }
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_markers_are_zero_sized_and_instantiable() {
        assert_eq!(core::mem::size_of::<Unit::AsType>(), 0);
        assert_eq!(core::mem::size_of::<Unit::Tt>(), 0);
        assert_eq!(core::mem::size_of::<Void::AsType>(), 0);
        let (_ty, _tt, _v) = (Unit::AsType, Unit::Tt, Void::AsType);
    }

    #[test]
    fn expr_kind_all_17_constructors_are_zero_sized() {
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
        assert_eq!(core::mem::size_of::<Dtt::ExprKind::InternalType>(), 0);
        assert_eq!(
            core::mem::size_of::<Dtt::ExprKind::Hole<SampleZfn, SampleZfnApp>>(),
            0
        );
    }

    #[test]
    fn prelude_reexports_all_judgements() {
        fn check_unit<T: Type, X: TypeCheck<T> + Eval>() {
            fn check_defeq<L: Eval, R: Eval>()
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
}
