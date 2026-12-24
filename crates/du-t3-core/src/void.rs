//! The `Void` kernel domain (`zenum Void {}` MLTT ABI with `elim::{small, large}` plus `Absurd`).

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — canonical values are exactly the constructors (none).
    pub(super) mod seal {
        /// The seal trait: implemented only by this domain's constructors (none).
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// Every sealed constructor passes the gate (none).
    impl<T: seal::Sealed> Gate for T {}

    /// The void type former.
    pub struct AsType;

    /// The void type former is an expression.
    impl Dtt::Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zenum;
    }

    /// The void type former is already in normal form.
    impl HasEval for AsType {
        type __NF = Self;
    }

    /// The void type is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: uninhabited (`zenum Void {}` has no constructors).
pub mod intro {
    use super::*;

    /// The introduction judgement for `Void` (uninhabited).
    pub trait Intro: Dtt::Intro + InferType<Type = AsType> {}
}

pub use intro::Intro;

/// The elimination position: both `small` (term-returning) and `large`
/// (universe-bumped `Type`-returning) zero-arm eliminators.
pub mod elim {
    use super::*;

    /// Term-level (small) elimination into `Type`.
    pub mod small {
        use super::*;

        /// The motive family over void points.
        pub trait Motive: Dtt::SmallMotive {
            /// The motive's value at a point.
            type At<P: self::Elim>: Type;
        }

        /// The match arms record — zero constructor arms.
        pub trait Matcher: Dtt::SmallMatcher {
            /// The matcher's motive.
            type Motive: self::Motive;
        }

        /// The small eliminator: every void point eliminates (inherits
        /// `large::Elim` so small motives can invoke large elimination).
        pub trait Elim: super::large::Elim + Dtt::SmallEliminator + Sized {
            /// The eliminator's recursion, checked at the motive's value on `Self`.
            type Rec<M: self::Matcher>: OfType<<M::Motive as self::Motive>::At<Self>>;
        }
    }

    /// Type-level (large) elimination into `LargerType` (`SortBump` / `SortWrap`).
    pub mod large {
        use core::marker::PhantomData;

        use super::*;

        /// The large-universe seal for `SortBump`.
        pub(super) mod seal {
            /// The seal trait: implemented only by `SortBump`.
            pub trait Sealed {}
        }

        /// The pub+sealed gate on `LargerType`.
        pub trait Gate: seal::Sealed {}
        impl<T: seal::Sealed> Gate for T {}

        /// The lifted universe sort for large elimination of `Void`.
        pub trait LargerType: Type + Gate + Dtt::LargerType {}

        /// The unique canonical sort inhabitant of `LargerType`.
        pub struct SortBump;

        impl Dtt::Expr for SortBump {
            type __DttExprKind = Dtt::ExprKind::SortBump<AsType>;
        }
        impl HasEval for SortBump {
            type __NF = Self;
        }
        impl Type for SortBump {}
        impl seal::Sealed for SortBump {}
        impl LargerType for SortBump {}

        /// A Tarski-style code in `LType: LargerType` decoding via `__DttUnwrap: Type`.
        pub trait LargeInfer<LType: LargerType>: InferType<Type: IsDefEq<LType>> + Dtt::LargeInfer {
            /// The decoded `Type` produced by large elimination.
            type __DttUnwrap: Type;
        }

        /// Canonical wrapper encoding any `OutTy: Type` into `SortBump`.
        pub struct SortWrap<OutTy>(PhantomData<fn() -> OutTy>);

        impl<OutTy> Dtt::Expr for SortWrap<OutTy> {
            type __DttExprKind = Dtt::ExprKind::SortWrap<AsType>;
        }
        impl<OutTy: Type> InferType for SortWrap<OutTy> {
            type Type = SortBump;
        }
        impl<OutTy: Type> LargeInfer<SortBump> for SortWrap<OutTy> {
            type __DttUnwrap = OutTy;
        }

        /// The large motive family over void points.
        pub trait Motive: Dtt::LargeMotive {
            /// The motive's lifted sort at a point.
            type At<P: self::Elim>: LargerType;
        }

        /// The zero-arm large match-arms record.
        pub trait Matcher: Dtt::LargeMatcher {
            /// The matcher's large motive.
            type Motive: self::Motive;
        }

        /// The large eliminator: every void point eliminates into `LargeInfer`.
        pub trait Elim: Intro + Dtt::LargeEliminator + Sized {
            /// The eliminator's large recursion.
            type Rec<M: self::Matcher>: LargeInfer<<M::Motive as self::Motive>::At<Self>>;
        }

        /// Default large motive mapping every point to `SortBump`.
        pub struct DefaultMotive;

        impl Dtt::Expr for DefaultMotive {
            type __DttExprKind = Dtt::ExprKind::DefaultMotive<AsType>;
        }
        impl Motive for DefaultMotive {
            type At<P: self::Elim> = SortBump;
        }
    }

    pub use small::{Elim, Matcher, Motive};
}

pub use elim::{Elim, Matcher, Motive};

/// Evaluated canonical normal-form values (sealed; uninhabited).
pub trait Value:
    Dtt::Value + Elim + HasEval<__NF = Self> + formation::Gate
{
}

/// The blanket witness of the value judgement (uninhabited).
impl<__Term: Elim + HasEval<__NF = Self> + formation::Gate> Value for __Term {}

/// Pure syntactic well-typed terms (no evaluation bound on `Self`).
pub trait Term: Dtt::Term + Intro + InferType<Type: IsDefEq<AsType>> {}

/// The blanket witness of the syntactic term judgement (uninhabited).
impl<__Term: Intro + InferType<Type: IsDefEq<AsType>>> Term for __Term {}

/// Normalizable expressions (normalization by evaluation; uninhabited).
pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}

/// The blanket witness of the normalizable expression judgement (uninhabited).
impl<__Term: Term + HasEval<__NF: Value>> Expr for __Term {}

/// The conversion position: empty — no constructors.
pub mod conv {}

/// The ex falso motive: any target type `T` at every void point.
pub struct AbsurdMotive<T: Type>(::core::marker::PhantomData<fn() -> T>);

/// `AbsurdMotive<T>` is a `Motive` expression over `Void::AsType`.
impl<T: Type> Dtt::Expr for AbsurdMotive<T> {
    type __DttExprKind = Dtt::ExprKind::Motive<AsType>;
}

/// `AbsurdMotive<T>` maps every void point to `T`.
impl<T: Type> elim::small::Motive for AbsurdMotive<T> {
    type At<P: elim::small::Elim> = T;
}

/// The ex falso matcher: pairs `AbsurdMotive<T>` into `Void::Matcher`.
pub struct AbsurdMatcher<T: Type>(::core::marker::PhantomData<fn() -> T>);

/// `AbsurdMatcher<T>` is a `Matcher` expression over `Void::AsType` and `AbsurdMotive<T>`.
impl<T: Type> Dtt::Expr for AbsurdMatcher<T> {
    type __DttExprKind = Dtt::ExprKind::Matcher<AsType, AbsurdMotive<T>>;
}

/// `AbsurdMatcher<T>` satisfies `Void::Matcher` vacuously (zero arms).
impl<T: Type> elim::small::Matcher for AbsurdMatcher<T> {
    type Motive = AbsurdMotive<T>;
}

/// Ex falso quodlibet: eliminates any normalizable void expression into a term
/// satisfying `OfType<T>` for any `T: Type`.
pub type Absurd<T: Type, V: Expr> = <Eval<V> as elim::small::Elim>::Rec<AbsurdMatcher<T>>;

/// Negative-polarity alias for `Void::Absurd`.
#[doc(hidden)]
pub type Absurd__LocalEval<T: Type, V: Expr> = Absurd<T, V>;
