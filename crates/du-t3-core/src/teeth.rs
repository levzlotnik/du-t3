//! Kernel regression teeth: compile-time assertions and runtime sanity tests
//! pinning the judgement traits and the uniform `Unit` domain contract.

#![allow(dead_code, unused_variables, unused_imports)]

use crate::prelude::*;

/// Sample open type for testing `TypeCheck` blanket discharge.
struct SampleType;
impl Expr for SampleType {
    type Kind = Dtt::ExprKind::Zenum;
}
impl Eval for SampleType {
    type Out = Self;
}
impl Type for SampleType {}

/// Sample term inhabiting `SampleType`.
struct SampleTerm;
impl Expr for SampleTerm {
    type Kind = Dtt::ExprKind::ZenumCtor;
}
impl Eval for SampleTerm {
    type Out = Self;
}
impl InferType for SampleTerm {
    type Type = SampleType;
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
    /// `<L as Eval>::Out == <R as Eval>::Out` whenever `L: IsDefEq<R>`.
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

    /// `Dtt::MetaKind` constructors satisfy `Dtt::MetaKind::AsTrait` and
    /// `TypeCheck<Dtt::MetaKind::AsType>`.
    fn meta_kind_checks()
    where
        Dtt::MetaKind::AsType: Type,
        Dtt::MetaKind::Zenum: Dtt::MetaKind::AsTrait + TypeCheck<Dtt::MetaKind::AsType>,
        Dtt::MetaKind::Zstruct: Dtt::MetaKind::AsTrait + TypeCheck<Dtt::MetaKind::AsType>,
        Dtt::MetaKind::DeclZfn: Dtt::MetaKind::AsTrait + TypeCheck<Dtt::MetaKind::AsType>,
        Dtt::MetaKind::Zfn: Dtt::MetaKind::AsTrait + TypeCheck<Dtt::MetaKind::AsType>,
    {
    }

    /// `Unit::AsType` implements `Dtt::IsDtt<Dtt::MetaKind::Zenum>`,
    /// `Dtt::Meta::Data<Unit::AsType>` satisfies `Dtt::Meta::AsTrait` with
    /// `Kind = Dtt::MetaKind::Zenum`, and `Unit::Tt` satisfies `IsDttTerm`.
    fn unit_meta_checks()
    where
        Dtt::Meta::AsType: Type,
        Unit::AsType: Dtt::Meta::Interface<Kind = Dtt::MetaKind::Zenum>
            + Dtt::IsDtt<Dtt::MetaKind::Zenum>,
        Dtt::Meta::Data<Unit::AsType>:
            Dtt::Meta::AsTrait<Kind = Dtt::MetaKind::Zenum> + TypeCheck<Dtt::Meta::AsType>,
        Dtt::Meta::Kind<Dtt::Meta::Data<Unit::AsType>>: IsDefEq<Dtt::MetaKind::Zenum>,
        Unit::Tt: Dtt::IsDttTerm<Dtt::MetaKind::Zenum>,
    {
    }

    /// `Void::AsType` is a `Type` registered as `Zenum`, and `Void::Absurd<T, V>`
    /// checks at any target type `T: Type` for any `V: Void::AsTrait`.
    fn void_checks<T: Type, V: Void::AsTrait>()
    where
        Void::AsType: Type
            + Dtt::Meta::Interface<Kind = Dtt::MetaKind::Zenum>
            + Dtt::IsDtt<Dtt::MetaKind::Zenum>,
        Void::Absurd<T, V>: TypeCheck<T>,
    {
    }
};

#[cfg(test)]
mod tests {
    use crate::prelude::*;

    #[test]
    fn unit_markers_are_zero_sized_and_instantiable() {
        assert_eq!(core::mem::size_of::<Unit::AsType>(), 0);
        assert_eq!(core::mem::size_of::<Unit::Tt>(), 0);
        assert_eq!(core::mem::size_of::<Void::AsType>(), 0);
        let (_ty, _tt, _v) = (Unit::AsType, Unit::Tt, Void::AsType);
    }

    #[test]
    fn dtt_meta_markers_are_zero_sized() {
        assert_eq!(core::mem::size_of::<Dtt::MetaKind::AsType>(), 0);
        assert_eq!(core::mem::size_of::<Dtt::MetaKind::Zenum>(), 0);
        assert_eq!(core::mem::size_of::<Dtt::MetaKind::Zstruct>(), 0);
        assert_eq!(core::mem::size_of::<Dtt::MetaKind::DeclZfn>(), 0);
        assert_eq!(core::mem::size_of::<Dtt::MetaKind::Zfn>(), 0);
        assert_eq!(core::mem::size_of::<Dtt::Meta::AsType>(), 0);
        assert_eq!(core::mem::size_of::<Dtt::Meta::Data<Unit::AsType>>(), 0);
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
        check_unit::<Dtt::MetaKind::AsType, Dtt::MetaKind::Zenum>();
        check_unit::<Dtt::Meta::AsType, Dtt::Meta::Data<Unit::AsType>>();
    }
}
