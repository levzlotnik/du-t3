//! `Dtt::Meta` — the metadata record domain (`type Kind: MetaKind::AsTrait`).

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — `AsTrait` points are exactly the data carriers.
    pub(super) mod seal {
        /// The seal trait: implemented only by `Data<I>`.
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// The `Meta` type former.
    pub struct AsType;

    impl Expr for AsType {
        type __DttExprKind = ExprKind::Zstruct;
    }
    impl Eval for AsType {
        type __DttEvalOut = Self;
    }
    /// `Meta::AsType` is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the record interface and the data carrier.
pub mod intro {
    use super::formation::{Gate, seal};
    use super::*;

    /// The record interface: every DTT item exposes its `MetaKind`.
    pub trait Interface {
        /// The construct kind of this DTT item.
        type Kind: MetaKind::AsTrait;
    }

    /// The data carrier of a `Meta::Interface` witness.
    pub struct Data<I: Interface>(::core::marker::PhantomData<fn() -> (I,)>);

    /// The carrier is sealed.
    impl<I: Interface> seal::Sealed for Data<I> {}

    /// The carrier passes the gate.
    impl<I: Interface> Gate for Data<I> {}

    /// The carrier is an expression.
    impl<I: Interface> Expr for Data<I> {
        type __DttExprKind = ExprKind::ZstructData<AsType>;
    }

    /// The carrier is already in normal form.
    impl<I: Interface> Eval for Data<I> {
        type __DttEvalOut = Self;
    }

    /// The carrier infers `Meta::AsType`.
    impl<I: Interface> InferType for Data<I> {
        type Type = AsType;
    }
}

pub use intro::{Data, Interface};

/// The elimination position: the motive, the matcher record, and the
/// eliminator.
pub mod elim {
    use super::*;

    /// The motive family over `Meta` points.
    pub trait Motive {
        /// The motive's value at a point.
        type At<P: HasElim>: Type;
    }

    /// The match arms record: the single data arm at the interface
    /// witness.
    pub trait Matcher {
        /// The matcher's motive.
        type Motive: Motive;

        /// The data arm.
        type Data<I: Interface>: TypeCheck<<Self::Motive as Motive>::At<Data<I>>>;
    }

    /// The eliminator: every `Meta` point eliminates.
    pub trait HasElim: Sized {
        /// The eliminator's output, checked at the motive's value on
        /// `Self`.
        type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
    }
}

pub use elim::{HasElim, Matcher, Motive};

/// The point judgement: gate, checking judgement, eliminator,
/// evaluation, and the `Kind` item together.
pub trait AsTrait: formation::Gate + TypeCheck<AsType> + HasElim + Eval {
    /// The construct kind of this metadata record.
    type Kind: MetaKind::AsTrait;
}

/// The carrier is the point, and `Kind` projects through `I`.
impl<I: Interface> AsTrait for Data<I> {
    type Kind = I::Kind;
}

/// The conversion position: the eliminator on the carrier.
pub mod conv {
    use super::*;

    /// The carrier eliminates to its arm at the interface witness.
    impl<I: Interface> HasElim for Data<I> {
        type Elim<M: Matcher> = M::Data<I>;
    }
}

/// The `Kind` projection.
pub type Kind<D: AsTrait> = <D as AsTrait>::Kind;
