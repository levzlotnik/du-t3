//! The `Unit` kernel domain (`zenum Unit { Tt }` ABI).

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — `AsTrait` points are exactly the constructors.
    pub(super) mod seal {
        /// The seal trait: implemented only by this domain's constructors.
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// The unit type former.
    pub struct AsType;

    /// The unit type former is an expression.
    impl Expr for AsType {
        type __DttExprKind = Dtt::ExprKind::Zenum;
    }

    /// The unit type former is already in normal form.
    impl Eval for AsType {
        type __DttEvalOut = Self;
    }

    /// The unit type is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the single constructor.
pub mod intro {
    use super::formation::{Gate, seal};
    use super::*;

    /// The canonical inhabitant of the unit type.
    pub struct Tt;

    /// `Tt` is sealed.
    impl seal::Sealed for Tt {}

    /// `Tt` passes the gate.
    impl Gate for Tt {}

    /// `Tt` is an expression.
    impl Expr for Tt {
        type __DttExprKind = Dtt::ExprKind::ZenumCtor<AsType>;
    }

    /// `Tt` is already in normal form.
    impl Eval for Tt {
        type __DttEvalOut = Self;
    }

    /// `Tt` infers the unit type.
    impl InferType for Tt {
        type Type = AsType;
    }
}

pub use intro::Tt;

/// The elimination position: the motive, the matcher record with the
/// inlined arm, and the eliminator.
pub mod elim {
    use super::*;

    /// The motive family over unit points.
    pub trait Motive: Dtt::Motive {
        /// The motive's value at a point.
        type At<P: HasElim>: Type;
    }

    /// The match arms record — exhaustive because the single arm rides
    /// directly on the matcher.
    pub trait Matcher: Dtt::Matcher {
        /// The matcher's motive.
        type Motive: Motive;

        /// The `Tt` arm.
        type Tt: TypeCheck<<Self::Motive as Motive>::At<Tt>>;
    }

    /// The eliminator: every unit point eliminates.
    pub trait HasElim: Dtt::HasElim + Sized {
        /// The eliminator's output, checked at the motive's value on
        /// `Self`.
        type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
    }
}

pub use elim::{HasElim, Matcher, Motive};

/// The point judgement: gate, checking judgement, eliminator, and evaluation
/// together.
pub trait AsTrait: Dtt::AsTrait + formation::Gate + TypeCheck<AsType> + HasElim + Eval {}

/// The blanket witness of the point judgement.
impl<Term: formation::Gate + TypeCheck<AsType> + HasElim + Eval> AsTrait for Term {}

/// The conversion position: the eliminator on the constructor.
pub mod conv {
    use super::*;

    /// `Tt` eliminates to its arm.
    impl HasElim for Tt {
        type Elim<M: Matcher> = M::Tt;
    }
}
