//! The `Void` kernel domain (`zenum Void {}` ABI plus `Absurd`).

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — `AsTrait` points are exactly the constructors (none).
    pub(super) mod seal {
        /// The seal trait: implemented only by this domain's constructors (none).
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// The void type former.
    pub struct AsType;

    /// The void type former is an expression.
    impl Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zenum;
    }

    /// The void type former is already in normal form.
    impl Eval for AsType {
        type __DttEvalOut = Self;
    }

    /// The void type is a type.
    impl Type for AsType {}

    /// `Void` registers as a `zenum` in the `Dtt` meta-domain.
    impl Dtt::Meta::Interface for AsType {
        type Kind = Dtt::MetaKind::Zenum;
    }

    /// `Void` carries the uniform `IsDtt` marker for `Zenum`.
    impl Dtt::IsDtt<Dtt::MetaKind::Zenum> for AsType {}
}

pub use formation::AsType;

/// The introduction position: empty — `zenum Void {}` has no constructors.
pub mod intro {}

/// The elimination position: the motive, the zero-arm matcher, and the
/// eliminator.
pub mod elim {
    use super::*;

    /// The motive family over void points.
    pub trait Motive {
        /// The motive's value at a point.
        type At<P: HasElim>: Type;
    }

    /// The match arms record — zero constructor arms.
    pub trait Matcher {
        /// The matcher's motive.
        type Motive: Motive;
    }

    /// The eliminator: every void point eliminates.
    pub trait HasElim: Sized {
        /// The eliminator's output, checked at the motive's value on
        /// `Self`.
        type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
    }
}

pub use elim::{HasElim, Matcher, Motive};

/// The point judgement: gate, checking judgement, eliminator, evaluation,
/// and `Dtt` term marker together.
pub trait AsTrait:
    formation::Gate
    + TypeCheck<AsType>
    + HasElim
    + Eval
    + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>
{
}

/// The blanket witness of the point judgement (uninhabited).
impl<
    Term: formation::Gate
        + TypeCheck<AsType>
        + HasElim
        + Eval
        + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>,
> AsTrait for Term
{
}

/// The conversion position: empty — no constructors.
pub mod conv {}

/// The ex falso motive: any target type `T` at every void point.
pub struct AbsurdMotive<T: Type>(::core::marker::PhantomData<fn() -> T>);

/// `AbsurdMotive<T>` is a `Motive` expression over `Void::AsType`.
impl<T: Type> Expr for AbsurdMotive<T> {
    type __DttExprKind = Dtt::ExprKind::Motive<AsType>;
}

/// `AbsurdMotive<T>` maps every void point to `T`.
impl<T: Type> elim::Motive for AbsurdMotive<T> {
    type At<P: elim::HasElim> = T;
}

/// The ex falso matcher: pairs `AbsurdMotive<T>` into `Void::Matcher`.
pub struct AbsurdMatcher<T: Type>(::core::marker::PhantomData<fn() -> T>);

/// `AbsurdMatcher<T>` is a `Matcher` expression over `Void::AsType` and `AbsurdMotive<T>`.
impl<T: Type> Expr for AbsurdMatcher<T> {
    type __DttExprKind = Dtt::ExprKind::Matcher<AsType, AbsurdMotive<T>>;
}

/// `AbsurdMatcher<T>` satisfies `Void::Matcher` vacuously (zero arms).
impl<T: Type> elim::Matcher for AbsurdMatcher<T> {
    type Motive = AbsurdMotive<T>;
}

/// Ex falso quodlibet: eliminates any `V: Void::AsTrait` into a term
/// satisfying `TypeCheck<T>` for any `T: Type`.
pub type Absurd<T: Type, V: AsTrait> = <V as elim::HasElim>::Elim<AbsurdMatcher<T>>;
