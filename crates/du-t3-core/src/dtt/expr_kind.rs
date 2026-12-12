//! `Dtt::ExprKind` — the 17-constructor relational syntactic kinds of every `Expr`.

use crate::{Dtt, Eval, Expr, InferType, Type, TypeCheck};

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

    /// `ExprKind::AsType` is a `Zenum` type former expression.
    impl Expr for AsType {
        type __DttExprKind = intro::Zenum;
    }

    /// `ExprKind::AsType` is already in normal form.
    impl Eval for AsType {
        type __DttEvalOut = Self;
    }

    /// `ExprKind::AsType` is a type.
    impl Type for AsType {}
}

pub use formation::AsType;

/// The introduction position: the 17 relational syntactic expression kinds.
pub mod intro {
    use core::marker::PhantomData;

    use super::formation::{Gate, seal};
    use super::*;

    /// Kind tag for `zenum` type formers (`{Zenum}::AsType<...>`).
    pub struct Zenum;
    impl seal::Sealed for Zenum {}
    impl Gate for Zenum {}
    impl Expr for Zenum {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl Eval for Zenum {
        type __DttEvalOut = Self;
    }
    impl InferType for Zenum {
        type Type = AsType;
    }

    /// Kind tag for `zenum` constructors (`{Zenum}::{Ctor}<...>`) belonging to `Of`.
    pub struct ZenumCtor<Of: Expr<__DttExprKind = Zenum>>(PhantomData<fn() -> Of>);
    impl<Of: Expr<__DttExprKind = Zenum>> seal::Sealed for ZenumCtor<Of> {}
    impl<Of: Expr<__DttExprKind = Zenum>> Gate for ZenumCtor<Of> {}
    impl<Of: Expr<__DttExprKind = Zenum>> Expr for ZenumCtor<Of> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Of: Expr<__DttExprKind = Zenum>> Eval for ZenumCtor<Of> {
        type __DttEvalOut = Self;
    }
    impl<Of: Expr<__DttExprKind = Zenum>> InferType for ZenumCtor<Of> {
        type Type = AsType;
    }

    /// Kind tag for `zstruct` type formers (`{Zstruct}::AsType<...>`).
    pub struct Zstruct;
    impl seal::Sealed for Zstruct {}
    impl Gate for Zstruct {}
    impl Expr for Zstruct {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl Eval for Zstruct {
        type __DttEvalOut = Self;
    }
    impl InferType for Zstruct {
        type Type = AsType;
    }

    /// Kind tag for `zstruct` data carriers (`{Zstruct}::Data<..., I>`) belonging to `Of`.
    pub struct ZstructData<Of: Expr<__DttExprKind = Zstruct>>(PhantomData<fn() -> Of>);
    impl<Of: Expr<__DttExprKind = Zstruct>> seal::Sealed for ZstructData<Of> {}
    impl<Of: Expr<__DttExprKind = Zstruct>> Gate for ZstructData<Of> {}
    impl<Of: Expr<__DttExprKind = Zstruct>> Expr for ZstructData<Of> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Of: Expr<__DttExprKind = Zstruct>> Eval for ZstructData<Of> {
        type __DttEvalOut = Self;
    }
    impl<Of: Expr<__DttExprKind = Zstruct>> InferType for ZstructData<Of> {
        type Type = AsType;
    }

    /// Kind tag for `decl zfn` Pi type formers (`{Sig}::AsType<...>`).
    pub struct Pi;
    impl seal::Sealed for Pi {}
    impl Gate for Pi {}
    impl Expr for Pi {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl Eval for Pi {
        type __DttEvalOut = Self;
    }
    impl InferType for Pi {
        type Type = AsType;
    }

    /// Kind tag for `decl zfn` lambda values (`{Sig}::Lambda<..., I>`) belonging to `Of`.
    pub struct PiLambda<Of: Expr<__DttExprKind = Pi>>(PhantomData<fn() -> Of>);
    impl<Of: Expr<__DttExprKind = Pi>> seal::Sealed for PiLambda<Of> {}
    impl<Of: Expr<__DttExprKind = Pi>> Gate for PiLambda<Of> {}
    impl<Of: Expr<__DttExprKind = Pi>> Expr for PiLambda<Of> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Of: Expr<__DttExprKind = Pi>> Eval for PiLambda<Of> {
        type __DttEvalOut = Self;
    }
    impl<Of: Expr<__DttExprKind = Pi>> InferType for PiLambda<Of> {
        type Type = AsType;
    }

    /// Kind tag for function term tokens (`{Zfn}::AsTerm`, named attachment handles).
    pub struct Zfn;
    impl seal::Sealed for Zfn {}
    impl Gate for Zfn {}
    impl Expr for Zfn {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl Eval for Zfn {
        type __DttEvalOut = Self;
    }
    impl InferType for Zfn {
        type Type = AsType;
    }

    /// Kind tag for unevaluated `zfn` applications (`{Zfn}::App<...>`) belonging to `Fn`.
    pub struct ZfnApp<Fn: Expr<__DttExprKind = Zfn>>(PhantomData<fn() -> Fn>);
    impl<Fn: Expr<__DttExprKind = Zfn>> seal::Sealed for ZfnApp<Fn> {}
    impl<Fn: Expr<__DttExprKind = Zfn>> Gate for ZfnApp<Fn> {}
    impl<Fn: Expr<__DttExprKind = Zfn>> Expr for ZfnApp<Fn> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Fn: Expr<__DttExprKind = Zfn>> Eval for ZfnApp<Fn> {
        type __DttEvalOut = Self;
    }
    impl<Fn: Expr<__DttExprKind = Zfn>> InferType for ZfnApp<Fn> {
        type Type = AsType;
    }

    /// Kind tag for higher-order Pi applications (`{Sig}::App<...>`) belonging to `Sig`.
    pub struct PiApp<Sig: Expr<__DttExprKind = Pi>>(PhantomData<fn() -> Sig>);
    impl<Sig: Expr<__DttExprKind = Pi>> seal::Sealed for PiApp<Sig> {}
    impl<Sig: Expr<__DttExprKind = Pi>> Gate for PiApp<Sig> {}
    impl<Sig: Expr<__DttExprKind = Pi>> Expr for PiApp<Sig> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Sig: Expr<__DttExprKind = Pi>> Eval for PiApp<Sig> {
        type __DttEvalOut = Self;
    }
    impl<Sig: Expr<__DttExprKind = Pi>> InferType for PiApp<Sig> {
        type Type = AsType;
    }

    /// Kind tag for ad-hoc signature attachment adapters linking `Sig` and `Fn`.
    pub struct PiAdapter<Sig: Expr<__DttExprKind = Pi>, Fn: Expr<__DttExprKind = Zfn>>(
        PhantomData<fn() -> (Sig, Fn)>,
    );
    impl<Sig: Expr<__DttExprKind = Pi>, Fn: Expr<__DttExprKind = Zfn>> seal::Sealed
        for PiAdapter<Sig, Fn>
    {
    }
    impl<Sig: Expr<__DttExprKind = Pi>, Fn: Expr<__DttExprKind = Zfn>> Gate
        for PiAdapter<Sig, Fn>
    {
    }
    impl<Sig: Expr<__DttExprKind = Pi>, Fn: Expr<__DttExprKind = Zfn>> Expr
        for PiAdapter<Sig, Fn>
    {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Sig: Expr<__DttExprKind = Pi>, Fn: Expr<__DttExprKind = Zfn>> Eval
        for PiAdapter<Sig, Fn>
    {
        type __DttEvalOut = Self;
    }
    impl<Sig: Expr<__DttExprKind = Pi>, Fn: Expr<__DttExprKind = Zfn>> InferType
        for PiAdapter<Sig, Fn>
    {
        type Type = AsType;
    }

    /// Kind tag for eliminator motives over domain `Dom`.
    pub struct Motive<Dom: Expr<__DttExprKind: IsDomainKind>>(PhantomData<fn() -> Dom>);
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> seal::Sealed for Motive<Dom> {}
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Gate for Motive<Dom> {}
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Expr for Motive<Dom> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> Eval for Motive<Dom> {
        type __DttEvalOut = Self;
    }
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> InferType for Motive<Dom> {
        type Type = AsType;
    }

    /// Kind tag for eliminator matchers over domain `Dom` and motive `Of`.
    pub struct Matcher<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = Motive<Dom>>>(
        PhantomData<fn() -> (Dom, Of)>,
    );
    impl<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = Motive<Dom>>> seal::Sealed
        for Matcher<Dom, Of>
    {
    }
    impl<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = Motive<Dom>>> Gate
        for Matcher<Dom, Of>
    {
    }
    impl<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = Motive<Dom>>> Expr
        for Matcher<Dom, Of>
    {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = Motive<Dom>>> Eval
        for Matcher<Dom, Of>
    {
        type __DttEvalOut = Self;
    }
    impl<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = Motive<Dom>>> InferType
        for Matcher<Dom, Of>
    {
        type Type = AsType;
    }

    /// Kind tag for match arm carriers belonging to `Matcher<Dom, M>`.
    pub struct MatchArm<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = Motive<Dom>>,
        Of: Expr<__DttExprKind = Matcher<Dom, M>>,
    >(PhantomData<fn() -> (Dom, M, Of)>);
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = Motive<Dom>>,
        Of: Expr<__DttExprKind = Matcher<Dom, M>>,
    > seal::Sealed for MatchArm<Dom, M, Of>
    {
    }
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = Motive<Dom>>,
        Of: Expr<__DttExprKind = Matcher<Dom, M>>,
    > Gate for MatchArm<Dom, M, Of>
    {
    }
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = Motive<Dom>>,
        Of: Expr<__DttExprKind = Matcher<Dom, M>>,
    > Expr for MatchArm<Dom, M, Of>
    {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = Motive<Dom>>,
        Of: Expr<__DttExprKind = Matcher<Dom, M>>,
    > Eval for MatchArm<Dom, M, Of>
    {
        type __DttEvalOut = Self;
    }
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = Motive<Dom>>,
        Of: Expr<__DttExprKind = Matcher<Dom, M>>,
    > InferType for MatchArm<Dom, M, Of>
    {
        type Type = AsType;
    }

    /// Kind tag for inline struct-literal carriers (`_struct_k::Carrier`) belonging to `Of`.
    pub struct StructCarrier<Of: Expr<__DttExprKind = Zstruct>>(PhantomData<fn() -> Of>);
    impl<Of: Expr<__DttExprKind = Zstruct>> seal::Sealed for StructCarrier<Of> {}
    impl<Of: Expr<__DttExprKind = Zstruct>> Gate for StructCarrier<Of> {}
    impl<Of: Expr<__DttExprKind = Zstruct>> Expr for StructCarrier<Of> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<Of: Expr<__DttExprKind = Zstruct>> Eval for StructCarrier<Of> {
        type __DttEvalOut = Self;
    }
    impl<Of: Expr<__DttExprKind = Zstruct>> InferType for StructCarrier<Of> {
        type Type = AsType;
    }

    /// Kind tag for compute-block capture carriers (`_block_k::LocalCapture`) inside `In`.
    pub struct Block<In: Expr<__DttExprKind = Zfn>>(PhantomData<fn() -> In>);
    impl<In: Expr<__DttExprKind = Zfn>> seal::Sealed for Block<In> {}
    impl<In: Expr<__DttExprKind = Zfn>> Gate for Block<In> {}
    impl<In: Expr<__DttExprKind = Zfn>> Expr for Block<In> {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<In: Expr<__DttExprKind = Zfn>> Eval for Block<In> {
        type __DttEvalOut = Self;
    }
    impl<In: Expr<__DttExprKind = Zfn>> InferType for Block<In> {
        type Type = AsType;
    }

    /// Kind tag for internal synthetic motive type formers (`MatchAsType`, `ApplyAsType`).
    pub struct InternalType;
    impl seal::Sealed for InternalType {}
    impl Gate for InternalType {}
    impl Expr for InternalType {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl Eval for InternalType {
        type __DttEvalOut = Self;
    }
    impl InferType for InternalType {
        type Type = AsType;
    }

    /// Kind tag for named typed holes (`?name`) inside function `In` and
    /// directly enclosed by carrier `Enclosing`.
    pub struct Hole<
        In: Expr<__DttExprKind = Zfn>,
        Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>,
    >(PhantomData<fn() -> (In, Enclosing)>);
    impl<In: Expr<__DttExprKind = Zfn>, Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>>
        seal::Sealed for Hole<In, Enclosing>
    {
    }
    impl<In: Expr<__DttExprKind = Zfn>, Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>> Gate
        for Hole<In, Enclosing>
    {
    }
    impl<In: Expr<__DttExprKind = Zfn>, Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>> Expr
        for Hole<In, Enclosing>
    {
        type __DttExprKind = ZenumCtor<AsType>;
    }
    impl<In: Expr<__DttExprKind = Zfn>, Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>> Eval
        for Hole<In, Enclosing>
    {
        type __DttEvalOut = Self;
    }
    impl<In: Expr<__DttExprKind = Zfn>, Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>>
        InferType for Hole<In, Enclosing>
    {
        type Type = AsType;
    }
}

pub use intro::{
    Block, Hole, InternalType, MatchArm, Matcher, Motive, Pi, PiAdapter, PiApp, PiLambda,
    StructCarrier, Zenum, ZenumCtor, Zfn, ZfnApp, Zstruct, ZstructData,
};

/// The elimination position: the motive, the exhaustive 17-arm matcher, and
/// the eliminator.
pub mod elim {
    use super::intro;
    use super::*;

    /// The motive family over `ExprKind` points.
    pub trait Motive: Dtt::Motive {
        /// The motive's value at a point.
        type At<P: HasElim>: Type;
    }

    /// The exhaustive match-arms record for all 17 `ExprKind` constructors.
    pub trait Matcher: Dtt::Matcher {
        /// The matcher's motive.
        type ElimMotive: Motive;

        /// The `Zenum` arm.
        type Zenum: TypeCheck<<Self::ElimMotive as Motive>::At<intro::Zenum>>;
        /// The `ZenumCtor` arm.
        type ZenumCtor<Of: Expr<__DttExprKind = intro::Zenum>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::ZenumCtor<Of>>,
        >;
        /// The `Zstruct` arm.
        type Zstruct: TypeCheck<<Self::ElimMotive as Motive>::At<intro::Zstruct>>;
        /// The `ZstructData` arm.
        type ZstructData<Of: Expr<__DttExprKind = intro::Zstruct>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::ZstructData<Of>>,
        >;
        /// The `Pi` arm.
        type Pi: TypeCheck<<Self::ElimMotive as Motive>::At<intro::Pi>>;
        /// The `PiLambda` arm.
        type PiLambda<Of: Expr<__DttExprKind = intro::Pi>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::PiLambda<Of>>,
        >;
        /// The `Zfn` arm.
        type Zfn: TypeCheck<<Self::ElimMotive as Motive>::At<intro::Zfn>>;
        /// The `ZfnApp` arm.
        type ZfnApp<Fn: Expr<__DttExprKind = intro::Zfn>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::ZfnApp<Fn>>,
        >;
        /// The `PiApp` arm.
        type PiApp<Sig: Expr<__DttExprKind = intro::Pi>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::PiApp<Sig>>,
        >;
        /// The `PiAdapter` arm.
        type PiAdapter<Sig: Expr<__DttExprKind = intro::Pi>, Fn: Expr<__DttExprKind = intro::Zfn>>:
            TypeCheck<<Self::ElimMotive as Motive>::At<intro::PiAdapter<Sig, Fn>>>;
        /// The `Motive` arm.
        type Motive<Dom: Expr<__DttExprKind: IsDomainKind>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::Motive<Dom>>,
        >;
        /// The `Matcher` arm.
        type Matcher<
            Dom: Expr<__DttExprKind: IsDomainKind>,
            Of: Expr<__DttExprKind = intro::Motive<Dom>>,
        >: TypeCheck<<Self::ElimMotive as Motive>::At<intro::Matcher<Dom, Of>>>;
        /// The `MatchArm` arm.
        type MatchArm<
            Dom: Expr<__DttExprKind: IsDomainKind>,
            M: Expr<__DttExprKind = intro::Motive<Dom>>,
            Of: Expr<__DttExprKind = intro::Matcher<Dom, M>>,
        >: TypeCheck<<Self::ElimMotive as Motive>::At<intro::MatchArm<Dom, M, Of>>>;
        /// The `StructCarrier` arm.
        type StructCarrier<Of: Expr<__DttExprKind = intro::Zstruct>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::StructCarrier<Of>>,
        >;
        /// The `Block` arm.
        type Block<In: Expr<__DttExprKind = intro::Zfn>>: TypeCheck<
            <Self::ElimMotive as Motive>::At<intro::Block<In>>,
        >;
        /// The `InternalType` arm.
        type InternalType: TypeCheck<<Self::ElimMotive as Motive>::At<intro::InternalType>>;
        /// The `Hole` arm.
        type Hole<
            In: Expr<__DttExprKind = intro::Zfn>,
            Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>,
        >: TypeCheck<<Self::ElimMotive as Motive>::At<intro::Hole<In, Enclosing>>>;
    }

    /// The eliminator: every `ExprKind` point eliminates.
    pub trait HasElim: Dtt::HasElim + Sized {
        /// The eliminator's output, checked at the motive's value on `Self`.
        type Elim<M: Matcher>: TypeCheck<<M::ElimMotive as Motive>::At<Self>>;
    }
}

pub use elim::HasElim;

/// The point judgement: gate, checking judgement, eliminator, and
/// evaluation together.
pub trait AsTrait: Dtt::AsTrait + formation::Gate + TypeCheck<AsType> + HasElim + Eval {}

/// The blanket witness of the point judgement.
impl<Term: formation::Gate + TypeCheck<AsType> + HasElim + Eval> AsTrait for Term {}

/// Sealed marker trait for the three domain type-former kinds: `Zenum`,
/// `Zstruct`, and `Pi`.
pub trait IsDomainKind: formation::seal::Sealed + AsTrait {}

impl IsDomainKind for intro::Zenum {}
impl IsDomainKind for intro::Zstruct {}
impl IsDomainKind for intro::Pi {}

/// Sealed marker trait for the five expression kinds that can directly enclose
/// a named typed hole: `ZfnApp`, `MatchArm`, `Matcher`, `Block`, and
/// `StructCarrier`.
pub trait IsHoleEnclosingKind: formation::seal::Sealed + AsTrait {}

impl<Fn: Expr<__DttExprKind = intro::Zfn>> IsHoleEnclosingKind for intro::ZfnApp<Fn> {}
impl<
    Dom: Expr<__DttExprKind: IsDomainKind>,
    M: Expr<__DttExprKind = intro::Motive<Dom>>,
    Of: Expr<__DttExprKind = intro::Matcher<Dom, M>>,
> IsHoleEnclosingKind for intro::MatchArm<Dom, M, Of>
{
}
impl<Dom: Expr<__DttExprKind: IsDomainKind>, Of: Expr<__DttExprKind = intro::Motive<Dom>>>
    IsHoleEnclosingKind for intro::Matcher<Dom, Of>
{
}
impl<In: Expr<__DttExprKind = intro::Zfn>> IsHoleEnclosingKind for intro::Block<In> {}
impl<Of: Expr<__DttExprKind = intro::Zstruct>> IsHoleEnclosingKind for intro::StructCarrier<Of> {}

/// The conversion position: the eliminator on each of the 17 constructors.
pub mod conv {
    use super::elim::Matcher as ElimMatcher;
    use super::intro;
    use super::*;

    /// `Zenum` eliminates to its arm.
    impl HasElim for intro::Zenum {
        type Elim<M: ElimMatcher> = M::Zenum;
    }

    /// `ZenumCtor` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Zenum>> HasElim for intro::ZenumCtor<Of> {
        type Elim<M: ElimMatcher> = M::ZenumCtor<Of>;
    }

    /// `Zstruct` eliminates to its arm.
    impl HasElim for intro::Zstruct {
        type Elim<M: ElimMatcher> = M::Zstruct;
    }

    /// `ZstructData` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Zstruct>> HasElim for intro::ZstructData<Of> {
        type Elim<M: ElimMatcher> = M::ZstructData<Of>;
    }

    /// `Pi` eliminates to its arm.
    impl HasElim for intro::Pi {
        type Elim<M: ElimMatcher> = M::Pi;
    }

    /// `PiLambda` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Pi>> HasElim for intro::PiLambda<Of> {
        type Elim<M: ElimMatcher> = M::PiLambda<Of>;
    }

    /// `Zfn` eliminates to its arm.
    impl HasElim for intro::Zfn {
        type Elim<M: ElimMatcher> = M::Zfn;
    }

    /// `ZfnApp` eliminates to its arm.
    impl<Fn: Expr<__DttExprKind = intro::Zfn>> HasElim for intro::ZfnApp<Fn> {
        type Elim<M: ElimMatcher> = M::ZfnApp<Fn>;
    }

    /// `PiApp` eliminates to its arm.
    impl<Sig: Expr<__DttExprKind = intro::Pi>> HasElim for intro::PiApp<Sig> {
        type Elim<M: ElimMatcher> = M::PiApp<Sig>;
    }

    /// `PiAdapter` eliminates to its arm.
    impl<Sig: Expr<__DttExprKind = intro::Pi>, Fn: Expr<__DttExprKind = intro::Zfn>> HasElim
        for intro::PiAdapter<Sig, Fn>
    {
        type Elim<M: ElimMatcher> = M::PiAdapter<Sig, Fn>;
    }

    /// `Motive` eliminates to its arm.
    impl<Dom: Expr<__DttExprKind: IsDomainKind>> HasElim for intro::Motive<Dom> {
        type Elim<M: ElimMatcher> = M::Motive<Dom>;
    }

    /// `Matcher` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        Of: Expr<__DttExprKind = intro::Motive<Dom>>,
    > HasElim for intro::Matcher<Dom, Of>
    {
        type Elim<M: ElimMatcher> = M::Matcher<Dom, Of>;
    }

    /// `MatchArm` eliminates to its arm.
    impl<
        Dom: Expr<__DttExprKind: IsDomainKind>,
        M: Expr<__DttExprKind = intro::Motive<Dom>>,
        Of: Expr<__DttExprKind = intro::Matcher<Dom, M>>,
    > HasElim for intro::MatchArm<Dom, M, Of>
    {
        type Elim<Mat: ElimMatcher> = Mat::MatchArm<Dom, M, Of>;
    }

    /// `StructCarrier` eliminates to its arm.
    impl<Of: Expr<__DttExprKind = intro::Zstruct>> HasElim for intro::StructCarrier<Of> {
        type Elim<M: ElimMatcher> = M::StructCarrier<Of>;
    }

    /// `Block` eliminates to its arm.
    impl<In: Expr<__DttExprKind = intro::Zfn>> HasElim for intro::Block<In> {
        type Elim<M: ElimMatcher> = M::Block<In>;
    }

    /// `InternalType` eliminates to its arm.
    impl HasElim for intro::InternalType {
        type Elim<M: ElimMatcher> = M::InternalType;
    }

    /// `Hole` eliminates to its arm.
    impl<In: Expr<__DttExprKind = intro::Zfn>, Enclosing: Expr<__DttExprKind: IsHoleEnclosingKind>>
        HasElim for intro::Hole<In, Enclosing>
    {
        type Elim<M: ElimMatcher> = M::Hole<In, Enclosing>;
    }
}
