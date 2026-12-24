//! The `Unit` kernel domain (`zenum Unit { Tt }` MLTT ABI with `elim::{small, large}`).

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — canonical values are exactly the constructors.
    pub(super) mod seal {
        /// The seal trait: implemented only by this domain's constructors.
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// Every sealed constructor passes the gate.
    impl<T: seal::Sealed> Gate for T {}

    /// The unit type former.
    pub struct AsType;

    /// The unit type former is an expression.
    impl Dtt::Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zenum;
    }

    /// The unit type former is already in normal form.
    impl HasEval for AsType {
        type __NF = Self;
    }

    /// The unit type is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the introduction judgement and the single
/// constructor.
pub mod intro {
    use super::formation::seal;
    use super::*;

    /// The introduction judgement: syntactic carrier and `InferType`.
    pub trait Intro: Dtt::Intro + InferType<Type = AsType> {}

    /// The canonical inhabitant of the unit type.
    pub struct Tt;

    /// `Tt` is an expression.
    impl Dtt::Expr for Tt {
        type __DttExprKind = Dtt::ExprKind::ZenumCtor<AsType>;
    }

    /// `Tt` infers the unit type.
    impl InferType for Tt {
        type Type = AsType;
    }

    /// `Tt` satisfies the introduction judgement.
    impl Intro for Tt {}

    /// Negative-polarity evaluation carrier for `Tt` (computes `Tt`'s NF).
    #[doc(hidden)]
    pub struct Tt__LocalEval;

    impl Dtt::Expr for Tt__LocalEval {
        type __DttExprKind = Dtt::ExprKind::InternalType;
    }

    impl HasEval for Tt__LocalEval {
        type __NF = Tt;
    }

    /// `Tt` evaluates by delegating to `Tt__LocalEval`.
    impl HasEval for Tt
    where
        Tt__LocalEval: HasEval,
    {
        type __NF = Eval<Tt__LocalEval>;
    }

    /// `Tt` is sealed.
    impl seal::Sealed for Tt {}
}

pub use intro::{Intro, Tt, Tt__LocalEval};

/// Lambda token for constructor `Unit::Tt`.
pub struct Tt__Lambda;

impl Dtt::Expr for Tt__Lambda {
    type __DttExprKind = Dtt::ExprKind::Zfn;
}

/// The elimination position: both `small` (term-returning) and `large`
/// (universe-bumped `Type`-returning) eliminators.
pub mod elim {
    use super::*;

    /// Term-level (small) elimination into `Type`.
    pub mod small {
        use super::*;

        /// The motive family over unit points.
        pub trait Motive: Dtt::SmallMotive {
            /// The motive's value at a point.
            type At<P: self::Elim>: Type;
        }

        /// The match arms record — exhaustive because the single arm rides
        /// directly on the matcher.
        pub trait Matcher: Dtt::SmallMatcher {
            /// The matcher's motive.
            type Motive: self::Motive;

            /// The `Tt` arm.
            type Tt: InferType<Type: IsDefEq<<Self::Motive as self::Motive>::At<Tt>>>;
        }

        /// The small eliminator: every unit point eliminates (inherits
        /// `large::Elim` so small motives can invoke large elimination).
        pub trait Elim: super::large::Elim + Dtt::SmallEliminator + Sized {
            /// The eliminator's recursion, checked at the motive's value on `Self`.
            type Rec<M: self::Matcher>: InferType<Type: IsDefEq<<M::Motive as self::Motive>::At<Self>>>;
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

        /// The lifted universe sort for large elimination of `Unit`.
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

        /// The large motive family over unit points.
        pub trait Motive: Dtt::LargeMotive {
            /// The motive's lifted sort at a point.
            type At<P: self::Elim>: LargerType;
        }

        /// The exhaustive large match-arms record.
        pub trait Matcher: Dtt::LargeMatcher {
            /// The matcher's large motive.
            type Motive: self::Motive;

            /// The `Tt` arm.
            type Tt: LargeInfer<<Self::Motive as self::Motive>::At<Tt>>;
        }

        /// The large eliminator: every unit point eliminates into `LargeInfer`.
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

/// Evaluated canonical normal-form values (sealed; inherits `InferType` from `Elim`).
pub trait Value:
    Dtt::Value + Elim + HasEval<__NF = Self> + formation::Gate
{
}

/// The blanket witness of the value judgement.
impl<__Term: Elim + HasEval<__NF = Self> + formation::Gate> Value for __Term {}

/// Pure syntactic well-typed terms (no evaluation bound on `Self`).
pub trait Term: Dtt::Term + Intro + InferType<Type: IsDefEq<AsType>> {}

/// The blanket witness of the syntactic term judgement.
impl<__Term: Intro + InferType<Type: IsDefEq<AsType>>> Term for __Term {}

/// Normalizable expressions (normalization by evaluation into `Value`).
pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}

/// The blanket witness of the normalizable expression judgement.
impl<__Term: Term + HasEval<__NF: Value>> Expr for __Term {}

/// The conversion position: the small and large eliminators on the constructor.
pub mod conv {
    use super::*;

    /// `Tt` large-eliminates to its arm.
    impl elim::large::Elim for Tt {
        type Rec<M: elim::large::Matcher> = M::Tt;
    }

    /// `Tt` small-eliminates to its arm.
    impl elim::small::Elim for Tt {
        type Rec<M: elim::small::Matcher> = M::Tt;
    }
}
