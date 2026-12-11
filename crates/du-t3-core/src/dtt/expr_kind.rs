//! `Dtt::ExprKind` — the 11 syntactic kinds of every `Expr`.

use super::*;

/// The formation position: the seal, the gate, and the type former.
pub mod formation {
    use super::*;

    /// The domain seal — `AsTrait` points are exactly the constructors.
    pub(super) mod seal {
        /// The seal trait: implemented only by `ExprKind`'s constructors.
        pub trait Sealed {}
    }

    /// The pub+sealed gate: public to name, sealed to implement.
    pub trait Gate: seal::Sealed {}

    /// The `ExprKind` type former.
    pub struct AsType;

    impl Expr for AsType {
        type Kind = intro::Zenum;
    }
    impl Eval for AsType {
        type Out = Self;
    }
    /// `ExprKind::AsType` is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the eleven syntactic expression kinds.
pub mod intro {
    use super::formation::{Gate, seal};
    use super::*;

    /// Kind tag for `zenum` type formers (`{Zenum}::AsType<...>`).
    pub struct Zenum;
    impl seal::Sealed for Zenum {}
    impl Gate for Zenum {}
    impl Expr for Zenum {
        type Kind = ZenumCtor;
    }
    impl Eval for Zenum {
        type Out = Self;
    }
    impl InferType for Zenum {
        type Type = AsType;
    }

    /// Kind tag for `zenum` constructors (`{Zenum}::{Ctor}<...>`).
    pub struct ZenumCtor;
    impl seal::Sealed for ZenumCtor {}
    impl Gate for ZenumCtor {}
    impl Expr for ZenumCtor {
        type Kind = ZenumCtor;
    }
    impl Eval for ZenumCtor {
        type Out = Self;
    }
    impl InferType for ZenumCtor {
        type Type = AsType;
    }

    /// Kind tag for `zstruct` type formers (`{Zstruct}::AsType<...>`).
    pub struct Zstruct;
    impl seal::Sealed for Zstruct {}
    impl Gate for Zstruct {}
    impl Expr for Zstruct {
        type Kind = ZenumCtor;
    }
    impl Eval for Zstruct {
        type Out = Self;
    }
    impl InferType for Zstruct {
        type Type = AsType;
    }

    /// Kind tag for `zstruct` data carriers (`{Zstruct}::Data<..., I>`).
    pub struct ZstructData;
    impl seal::Sealed for ZstructData {}
    impl Gate for ZstructData {}
    impl Expr for ZstructData {
        type Kind = ZenumCtor;
    }
    impl Eval for ZstructData {
        type Out = Self;
    }
    impl InferType for ZstructData {
        type Type = AsType;
    }

    /// Kind tag for `decl zfn` Pi type formers (`{Sig}::AsType<...>`).
    pub struct Pi;
    impl seal::Sealed for Pi {}
    impl Gate for Pi {}
    impl Expr for Pi {
        type Kind = ZenumCtor;
    }
    impl Eval for Pi {
        type Out = Self;
    }
    impl InferType for Pi {
        type Type = AsType;
    }

    /// Kind tag for `decl zfn` lambda values (`{Sig}::Lambda<..., I>`).
    pub struct PiLambda;
    impl seal::Sealed for PiLambda {}
    impl Gate for PiLambda {}
    impl Expr for PiLambda {
        type Kind = ZenumCtor;
    }
    impl Eval for PiLambda {
        type Out = Self;
    }
    impl InferType for PiLambda {
        type Type = AsType;
    }

    /// Kind tag for higher-order Pi applications (`{Sig}::App<...>`, attachments).
    pub struct PiApp;
    impl seal::Sealed for PiApp {}
    impl Gate for PiApp {}
    impl Expr for PiApp {
        type Kind = ZenumCtor;
    }
    impl Eval for PiApp {
        type Out = Self;
    }
    impl InferType for PiApp {
        type Type = AsType;
    }

    /// Kind tag for function term tokens (`{Zfn}::AsTerm`, named attachment handles).
    pub struct Zfn;
    impl seal::Sealed for Zfn {}
    impl Gate for Zfn {}
    impl Expr for Zfn {
        type Kind = ZenumCtor;
    }
    impl Eval for Zfn {
        type Out = Self;
    }
    impl InferType for Zfn {
        type Type = AsType;
    }

    /// Kind tag for unevaluated `zfn` applications (`{Zfn}::App<...>`).
    pub struct ZfnApp;
    impl seal::Sealed for ZfnApp {}
    impl Gate for ZfnApp {}
    impl Expr for ZfnApp {
        type Kind = ZenumCtor;
    }
    impl Eval for ZfnApp {
        type Out = Self;
    }
    impl InferType for ZfnApp {
        type Type = AsType;
    }

    /// Kind tag for internal `_match_k` arm carriers and motive formers.
    pub struct MatchArm;
    impl seal::Sealed for MatchArm {}
    impl Gate for MatchArm {}
    impl Expr for MatchArm {
        type Kind = ZenumCtor;
    }
    impl Eval for MatchArm {
        type Out = Self;
    }
    impl InferType for MatchArm {
        type Type = AsType;
    }

    /// Kind tag reserved for typed holes (`?`).
    pub struct Hole;
    impl seal::Sealed for Hole {}
    impl Gate for Hole {}
    impl Expr for Hole {
        type Kind = ZenumCtor;
    }
    impl Eval for Hole {
        type Out = Self;
    }
    impl InferType for Hole {
        type Type = AsType;
    }
}

pub use intro::{
    Hole, MatchArm, Pi, PiApp, PiLambda, Zenum, ZenumCtor, Zfn, ZfnApp, Zstruct, ZstructData,
};

/// The elimination position: the motive, the exhaustive matcher, and
/// the eliminator.
pub mod elim {
    use super::*;

    /// The motive family over `ExprKind` points.
    pub trait Motive {
        /// The motive's value at a point.
        type At<P: HasElim>: Type;
    }

    /// The exhaustive match-arms record for `ExprKind`.
    pub trait Matcher {
        /// The matcher's motive.
        type Motive: Motive;

        /// The `Zenum` arm.
        type Zenum: TypeCheck<<Self::Motive as Motive>::At<Zenum>>;
        /// The `ZenumCtor` arm.
        type ZenumCtor: TypeCheck<<Self::Motive as Motive>::At<ZenumCtor>>;
        /// The `Zstruct` arm.
        type Zstruct: TypeCheck<<Self::Motive as Motive>::At<Zstruct>>;
        /// The `ZstructData` arm.
        type ZstructData: TypeCheck<<Self::Motive as Motive>::At<ZstructData>>;
        /// The `Pi` arm.
        type Pi: TypeCheck<<Self::Motive as Motive>::At<Pi>>;
        /// The `PiLambda` arm.
        type PiLambda: TypeCheck<<Self::Motive as Motive>::At<PiLambda>>;
        /// The `PiApp` arm.
        type PiApp: TypeCheck<<Self::Motive as Motive>::At<PiApp>>;
        /// The `Zfn` arm.
        type Zfn: TypeCheck<<Self::Motive as Motive>::At<Zfn>>;
        /// The `ZfnApp` arm.
        type ZfnApp: TypeCheck<<Self::Motive as Motive>::At<ZfnApp>>;
        /// The `MatchArm` arm.
        type MatchArm: TypeCheck<<Self::Motive as Motive>::At<MatchArm>>;
        /// The `Hole` arm.
        type Hole: TypeCheck<<Self::Motive as Motive>::At<Hole>>;
    }

    /// The eliminator: every `ExprKind` point eliminates.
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

    /// `ZenumCtor` eliminates to its arm.
    impl HasElim for ZenumCtor {
        type Elim<M: Matcher> = M::ZenumCtor;
    }

    /// `Zstruct` eliminates to its arm.
    impl HasElim for Zstruct {
        type Elim<M: Matcher> = M::Zstruct;
    }

    /// `ZstructData` eliminates to its arm.
    impl HasElim for ZstructData {
        type Elim<M: Matcher> = M::ZstructData;
    }

    /// `Pi` eliminates to its arm.
    impl HasElim for Pi {
        type Elim<M: Matcher> = M::Pi;
    }

    /// `PiLambda` eliminates to its arm.
    impl HasElim for PiLambda {
        type Elim<M: Matcher> = M::PiLambda;
    }

    /// `PiApp` eliminates to its arm.
    impl HasElim for PiApp {
        type Elim<M: Matcher> = M::PiApp;
    }

    /// `Zfn` eliminates to its arm.
    impl HasElim for Zfn {
        type Elim<M: Matcher> = M::Zfn;
    }

    /// `ZfnApp` eliminates to its arm.
    impl HasElim for ZfnApp {
        type Elim<M: Matcher> = M::ZfnApp;
    }

    /// `MatchArm` eliminates to its arm.
    impl HasElim for MatchArm {
        type Elim<M: Matcher> = M::MatchArm;
    }

    /// `Hole` eliminates to its arm.
    impl HasElim for Hole {
        type Elim<M: Matcher> = M::Hole;
    }
}
