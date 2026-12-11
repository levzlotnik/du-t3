//! `Dtt::MetaKind` — the four DTT construct kinds (`Zenum`, `Zstruct`,
//! `DeclZfn`, `Zfn`).

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — `AsTrait` points are exactly the constructors.
    pub(super) mod seal {
        /// The seal trait: implemented only by `MetaKind`'s constructors.
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// The `MetaKind` type former.
    pub struct AsType;

    impl Expr for AsType {
        type __DttExprKind = ExprKind::Zenum;
    }
    impl Eval for AsType {
        type __DttEvalOut = Self;
    }
    /// `MetaKind::AsType` is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the four construct kinds.
pub mod intro {
    use super::formation::{Gate, seal};
    use super::*;

    /// Kind tag for `zenum` inductive domains.
    pub struct Zenum;
    impl seal::Sealed for Zenum {}
    impl Gate for Zenum {}
    impl Expr for Zenum {
        type __DttExprKind = ExprKind::ZenumCtor<AsType>;
    }
    impl Eval for Zenum {
        type __DttEvalOut = Self;
    }
    impl InferType for Zenum {
        type Type = AsType;
    }

    /// Kind tag for `zstruct` record domains.
    pub struct Zstruct;
    impl seal::Sealed for Zstruct {}
    impl Gate for Zstruct {}
    impl Expr for Zstruct {
        type __DttExprKind = ExprKind::ZenumCtor<AsType>;
    }
    impl Eval for Zstruct {
        type __DttEvalOut = Self;
    }
    impl InferType for Zstruct {
        type Type = AsType;
    }

    /// Kind tag for `decl zfn` function-signature domains.
    pub struct DeclZfn;
    impl seal::Sealed for DeclZfn {}
    impl Gate for DeclZfn {}
    impl Expr for DeclZfn {
        type __DttExprKind = ExprKind::ZenumCtor<AsType>;
    }
    impl Eval for DeclZfn {
        type __DttEvalOut = Self;
    }
    impl InferType for DeclZfn {
        type Type = AsType;
    }

    /// Kind tag for `zfn` function definitions.
    pub struct Zfn;
    impl seal::Sealed for Zfn {}
    impl Gate for Zfn {}
    impl Expr for Zfn {
        type __DttExprKind = ExprKind::ZenumCtor<AsType>;
    }
    impl Eval for Zfn {
        type __DttEvalOut = Self;
    }
    impl InferType for Zfn {
        type Type = AsType;
    }
}

pub use intro::{DeclZfn, Zenum, Zfn, Zstruct};

/// The elimination position: the motive, the exhaustive matcher, and
/// the eliminator.
pub mod elim {
    use super::*;

    /// The motive family over `MetaKind` points.
    pub trait Motive {
        /// The motive's value at a point.
        type At<P: HasElim>: Type;
    }

    /// The exhaustive match-arms record for `MetaKind`.
    pub trait Matcher {
        /// The matcher's motive.
        type Motive: Motive;

        /// The `Zenum` arm.
        type Zenum: TypeCheck<<Self::Motive as Motive>::At<Zenum>>;
        /// The `Zstruct` arm.
        type Zstruct: TypeCheck<<Self::Motive as Motive>::At<Zstruct>>;
        /// The `DeclZfn` arm.
        type DeclZfn: TypeCheck<<Self::Motive as Motive>::At<DeclZfn>>;
        /// The `Zfn` arm.
        type Zfn: TypeCheck<<Self::Motive as Motive>::At<Zfn>>;
    }

    /// The eliminator: every `MetaKind` point eliminates.
    pub trait HasElim: Sized {
        /// The eliminator's output, checked at the motive's value on
        /// `Self`.
        type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
    }
}

pub use elim::{HasElim, Matcher, Motive};

/// The point judgement: gate, checking judgement, eliminator, and
/// evaluation together.
pub trait AsTrait: formation::Gate + TypeCheck<AsType> + HasElim + Eval {}

/// The blanket witness of the point judgement.
impl<Term: formation::Gate + TypeCheck<AsType> + HasElim + Eval> AsTrait for Term {}

/// The conversion position: the eliminator on each constructor.
pub mod conv {
    use super::*;

    /// `Zenum` eliminates to its arm.
    impl HasElim for Zenum {
        type Elim<M: Matcher> = M::Zenum;
    }

    /// `Zstruct` eliminates to its arm.
    impl HasElim for Zstruct {
        type Elim<M: Matcher> = M::Zstruct;
    }

    /// `DeclZfn` eliminates to its arm.
    impl HasElim for DeclZfn {
        type Elim<M: Matcher> = M::DeclZfn;
    }

    /// `Zfn` eliminates to its arm.
    impl HasElim for Zfn {
        type Elim<M: Matcher> = M::Zfn;
    }
}
