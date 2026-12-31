//! Deep-embedded, statically type-safe mirror of `du_t3_core::Dtt::ExprKind`.
//!
//! Every one of the 30 relational constructors carries typed child structs
//! mirroring the exact kernel bounds (`IsDomainKind`, `Motive<Dom>`,
//! `Matcher<Dom, Motive<Dom>>`, `MatchArm<Dom, M, Matcher<Dom, M>>`,
//! `Block<Fn>`, `Match<Fn>`, `PiMotiveStep<Dom, M, Of>`, `PiMotiveLam<Sig, Fn>`,
//! `Hole<Fn>`, ...). No untyped `Ty<'tcx>` child fields exist in [`ExprKind`].

#![allow(dead_code)]

use rustc_hir::def_id::DefId;
use rustc_middle::ty::Ty;
use rustc_span::Symbol;

use super::ids::{DeclZfnId, DomainId, ZenumId, ZfnTarget, ZstructId};

/// A `zenum` type-former expression (`Dom::AsType<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZenumTypeExpr<'tcx> {
    /// The `Dom::AsType<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Dom::formation::AsType` struct `DefId`.
    pub def_id: DefId,
    /// Owning `zenum` module ID.
    pub mod_id: ZenumId,
}

/// A `zstruct` type-former expression (`Dom::AsType<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZstructTypeExpr<'tcx> {
    /// The `Dom::AsType<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Dom::formation::AsType` struct `DefId`.
    pub def_id: DefId,
    /// Owning `zstruct` module ID.
    pub mod_id: ZstructId,
}

/// A `decl zfn` Pi type-former expression (`Sig::AsType<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiTypeExpr<'tcx> {
    /// The `Sig::AsType<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Sig::formation::AsType` struct `DefId`.
    pub def_id: DefId,
    /// Owning `decl zfn` module ID.
    pub mod_id: DeclZfnId,
}

/// Any of the three domain type-former expressions (`IsDomainKind`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainTypeExpr<'tcx> {
    /// A `zenum` domain type former.
    Zenum(ZenumTypeExpr<'tcx>),
    /// A `zstruct` domain type former.
    Zstruct(ZstructTypeExpr<'tcx>),
    /// A `decl zfn` Pi domain type former.
    Pi(PiTypeExpr<'tcx>),
}

impl<'tcx> DomainTypeExpr<'tcx> {
    /// The underlying domain `AsType<...>` type.
    pub fn ty(&self) -> Ty<'tcx> {
        match self {
            DomainTypeExpr::Zenum(e) => e.ty,
            DomainTypeExpr::Zstruct(e) => e.ty,
            DomainTypeExpr::Pi(e) => e.ty,
        }
    }

    /// The `formation::AsType` struct `DefId`.
    pub fn def_id(&self) -> DefId {
        match self {
            DomainTypeExpr::Zenum(e) => e.def_id,
            DomainTypeExpr::Zstruct(e) => e.def_id,
            DomainTypeExpr::Pi(e) => e.def_id,
        }
    }

    /// The owning typed [`DomainId`].
    pub fn domain_id(&self) -> DomainId {
        match self {
            DomainTypeExpr::Zenum(e) => DomainId::Zenum(e.mod_id),
            DomainTypeExpr::Zstruct(e) => DomainId::Zstruct(e.mod_id),
            DomainTypeExpr::Pi(e) => DomainId::DeclZfn(e.mod_id),
        }
    }
}

/// A `zenum` constructor expression (`Dom::Ctor<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZenumCtorExpr<'tcx> {
    /// The constructor type.
    pub ty: Ty<'tcx>,
    /// The constructor struct `DefId`.
    pub def_id: DefId,
    /// Owning `zenum` type former.
    pub of: ZenumTypeExpr<'tcx>,
}

/// A `zstruct` data-carrier expression (`Dom::Data<..., I>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZstructDataExpr<'tcx> {
    /// The `Data<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Data` struct `DefId`.
    pub def_id: DefId,
    /// Owning `zstruct` type former.
    pub of: ZstructTypeExpr<'tcx>,
}

/// A `decl zfn` lambda expression (`Sig::Lambda<..., I>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiLambdaExpr<'tcx> {
    /// The `Lambda<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Lambda` struct `DefId`.
    pub def_id: DefId,
    /// Owning `decl zfn` Pi type former.
    pub of: PiTypeExpr<'tcx>,
}

/// A function term token (`Fn::AsTerm` or a named attachment handle).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZfnTermExpr<'tcx> {
    /// The term-token type.
    pub ty: Ty<'tcx>,
    /// The `AsTerm` or named-handle struct `DefId`.
    pub def_id: DefId,
    /// Whether this token names a standalone `zfn` module or a named handle.
    pub target: ZfnTarget,
}

/// An unevaluated standalone `zfn` application (`Fn<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZfnAppExpr<'tcx> {
    /// The `Fn<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Fn` struct `DefId`.
    pub def_id: DefId,
    /// Owning function term token.
    pub fn_term: ZfnTermExpr<'tcx>,
}

/// A higher-order Pi application (`Sig::App<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiAppExpr<'tcx> {
    /// The `App<...>` type.
    pub ty: Ty<'tcx>,
    /// The `App` struct `DefId`.
    pub def_id: DefId,
    /// Owning `decl zfn` Pi type former.
    pub sig: PiTypeExpr<'tcx>,
}

/// An eliminator motive expression (`Motive<...>` or `OuterMotive<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MotiveExpr<'tcx> {
    /// The motive type.
    pub ty: Ty<'tcx>,
    /// The motive struct `DefId`.
    pub def_id: DefId,
    /// Eliminated domain type former (`IsDomainKind`).
    pub dom: DomainTypeExpr<'tcx>,
}

/// Closed union of the three motive expression kinds, mirroring
/// `du_t3_core::Dtt::ExprKind::IsMotiveKind<Dom>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MotiveLikeExpr<'tcx> {
    /// User/match motive (`_match_k::Motive<...>`).
    Motive(MotiveExpr<'tcx>),
    /// Domain default large motive (`elim::large::DefaultMotive<...>`).
    DefaultMotive(DefaultMotiveExpr<'tcx>),
    /// Domain `below::BRecMotive<...>` pair motive.
    BRecMotive(BRecMotiveExpr<'tcx>),
}

impl<'tcx> MotiveLikeExpr<'tcx> {
    /// The underlying `Ty<'tcx>`.
    pub fn ty(&self) -> Ty<'tcx> {
        match self {
            MotiveLikeExpr::Motive(e) => e.ty,
            MotiveLikeExpr::DefaultMotive(e) => e.ty,
            MotiveLikeExpr::BRecMotive(e) => e.ty,
        }
    }

    /// The primary ADT `DefId`.
    pub fn def_id(&self) -> DefId {
        match self {
            MotiveLikeExpr::Motive(e) => e.def_id,
            MotiveLikeExpr::DefaultMotive(e) => e.def_id,
            MotiveLikeExpr::BRecMotive(e) => e.def_id,
        }
    }

    /// Owning domain ID of the motive.
    pub fn domain_id(&self) -> DomainId {
        match self {
            MotiveLikeExpr::Motive(e) => e.dom.domain_id(),
            MotiveLikeExpr::DefaultMotive(e) => e.dom.domain_id(),
            MotiveLikeExpr::BRecMotive(e) => DomainId::Zenum(e.dom.mod_id),
        }
    }

    /// Owning domain type former `DefId`.
    pub fn dom_def_id(&self) -> DefId {
        match self {
            MotiveLikeExpr::Motive(e) => e.dom.def_id(),
            MotiveLikeExpr::DefaultMotive(e) => e.dom.def_id(),
            MotiveLikeExpr::BRecMotive(e) => e.dom.def_id,
        }
    }

    /// Whether this motive is `elim::large::DefaultMotive`.
    pub fn is_default_motive(&self) -> bool {
        matches!(self, MotiveLikeExpr::DefaultMotive(_))
    }
}

/// Closed union of the two matcher/step expression kinds, mirroring
/// `du_t3_core::Dtt::ExprKind::IsMatcherKind<Dom, M>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatcherLikeExpr<'tcx> {
    /// Standard small or large matcher (`_match_k::Matcher<...>`).
    Matcher(MatcherExpr<'tcx>),
    /// Course-of-values `below::BRecStep` implementation (`_match_k::StepImpl<...>`).
    BRecStepImpl(BRecStepImplExpr<'tcx>),
}

impl<'tcx> MatcherLikeExpr<'tcx> {
    /// The underlying `Ty<'tcx>`.
    pub fn ty(&self) -> Ty<'tcx> {
        match self {
            MatcherLikeExpr::Matcher(e) => e.ty,
            MatcherLikeExpr::BRecStepImpl(e) => e.ty,
        }
    }

    /// The primary ADT `DefId`.
    pub fn def_id(&self) -> DefId {
        match self {
            MatcherLikeExpr::Matcher(e) => e.def_id,
            MatcherLikeExpr::BRecStepImpl(e) => e.def_id,
        }
    }

    /// Associated motive struct `DefId`.
    pub fn motive_def_id(&self) -> DefId {
        match self {
            MatcherLikeExpr::Matcher(e) => e.motive.def_id(),
            MatcherLikeExpr::BRecStepImpl(e) => e.motive.def_id,
        }
    }

    /// Owning domain ID.
    pub fn domain_id(&self) -> DomainId {
        match self {
            MatcherLikeExpr::Matcher(e) => e.motive.domain_id(),
            MatcherLikeExpr::BRecStepImpl(e) => e.motive.dom.domain_id(),
        }
    }
}

/// An eliminator matcher expression (`Matcher<...>` or `OuterMatcher<...>`).
///
/// The invariant `dom == motive.dom` is verified during decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatcherExpr<'tcx> {
    /// The matcher type.
    pub ty: Ty<'tcx>,
    /// The matcher struct `DefId`.
    pub def_id: DefId,
    /// Associated motive expression (which carries the eliminated domain).
    pub motive: MotiveLikeExpr<'tcx>,
}

impl<'tcx> MatcherExpr<'tcx> {
    /// The eliminated domain ID.
    pub fn domain_id(&self) -> DomainId {
        self.motive.domain_id()
    }
}

/// A match arm carrier expression (`_match_k::Arm{Ctor}<...>`).
///
/// The invariants `dom == matcher.dom` and `motive == matcher.motive`
/// are verified during decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArmExpr<'tcx> {
    /// The arm carrier type.
    pub ty: Ty<'tcx>,
    /// The `Arm{Ctor}` struct `DefId`.
    pub def_id: DefId,
    /// Associated matcher or `BRecStepImpl` expression.
    pub matcher: MatcherLikeExpr<'tcx>,
}

impl<'tcx> MatchArmExpr<'tcx> {
    /// The eliminated domain ID.
    pub fn domain_id(&self) -> DomainId {
        self.matcher.domain_id()
    }
}

/// An inline struct-literal carrier expression (`_struct_k::Carrier<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StructCarrierExpr<'tcx> {
    /// The `Carrier<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Carrier` struct `DefId`.
    pub def_id: DefId,
    /// Target `zstruct` type former.
    pub of: ZstructTypeExpr<'tcx>,
}

/// A compute-block carrier expression (`_block_k::Block<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockExpr<'tcx> {
    /// The `Block<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Block` struct `DefId`.
    pub def_id: DefId,
    /// Enclosing `zfn` term token (`__fn::AsTerm`).
    pub owner: ZfnTermExpr<'tcx>,
}

/// A nested match carrier expression (`_match_k::Match<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchExpr<'tcx> {
    /// The `Match<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Match` struct `DefId`.
    pub def_id: DefId,
    /// Enclosing `zfn` term token (`__fn::AsTerm`).
    pub owner: ZfnTermExpr<'tcx>,
}

/// A `RecStrategy::PiMotive` per-constructor arm step carrier (`_match_0::Step_<Ctor>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiMotiveStepExpr<'tcx> {
    /// The `Step_<Ctor>` type.
    pub ty: Ty<'tcx>,
    /// The `Step_<Ctor>` struct `DefId`.
    pub def_id: DefId,
    /// Associated matcher or `BRecStepImpl` expression.
    pub matcher: MatcherLikeExpr<'tcx>,
}

/// A `RecStrategy::PiMotive` per-constructor lambda witness (`_match_0::Lam_<Ctor>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiMotiveLamExpr<'tcx> {
    /// The `Lam_<Ctor>` type.
    pub ty: Ty<'tcx>,
    /// The `Lam_<Ctor>` struct `DefId`.
    pub def_id: DefId,
    /// Target synthetic Pi signature (`_pi_motive::AsType`).
    pub sig: PiTypeExpr<'tcx>,
    /// Enclosing `zfn` term token (`__fn::AsTerm`).
    pub owner: ZfnTermExpr<'tcx>,
}

/// A `_match_k::MatchAsType` motive type former.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchAsTypeExpr<'tcx> {
    /// The `MatchAsType` type former.
    pub ty: Ty<'tcx>,
    /// The struct `DefId`.
    pub def_id: DefId,
}

/// A `__du_t3_compute_<Fn>::TypeSort` type-returning sort.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeSortExpr<'tcx> {
    /// The `TypeSort` type former.
    pub ty: Ty<'tcx>,
    /// The struct `DefId`.
    pub def_id: DefId,
}

/// An erased index argument slot placeholder (`Dtt::ExprKind::IndexPlaceholder`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexPlaceholderExpr<'tcx> {
    /// The placeholder type.
    pub ty: Ty<'tcx>,
    /// The struct `DefId`.
    pub def_id: DefId,
}

/// Closed union of the eight expression kinds that can directly enclose a
/// named typed hole, mirroring `du_t3_core::Dtt::ExprKind::IsHoleEnclosingKind`
/// (`ZfnApp`, `MatchArm`, `Matcher`, `BRecStepImpl`, `Block`, `Match`,
/// `PiMotiveStep`, and `StructCarrier`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoleEnclosingExpr<'tcx> {
    /// Direct body of a `zfn` (`__fn::App<...>`).
    ZfnApp(ZfnAppExpr<'tcx>),
    /// Specific match arm carrier (`_match_k::Arm{Ctor}<...>`).
    MatchArm(MatchArmExpr<'tcx>),
    /// Pi-motive match arm step carrier (`_match_0::Step_<Ctor><...>`).
    PiMotiveStep(PiMotiveStepExpr<'tcx>),
    /// Match scrutinee (`_match_k::Matcher<...>`).
    Matcher(MatcherExpr<'tcx>),
    /// Course-of-values match step (`_match_k::StepImpl<...>`).
    BRecStepImpl(BRecStepImplExpr<'tcx>),
    /// Compute block (`_block_k::Block<...>`).
    Block(BlockExpr<'tcx>),
    /// Nested match carrier (`_match_k::Match<...>`).
    Match(MatchExpr<'tcx>),
    /// Inline struct-literal carrier (`_struct_k::Carrier<...>`).
    StructCarrier(StructCarrierExpr<'tcx>),
}

impl<'tcx> HoleEnclosingExpr<'tcx> {
    /// Underlying `Ty<'tcx>` of the enclosing carrier expression.
    pub fn ty(&self) -> Ty<'tcx> {
        match self {
            HoleEnclosingExpr::ZfnApp(e) => e.ty,
            HoleEnclosingExpr::MatchArm(e) => e.ty,
            HoleEnclosingExpr::PiMotiveStep(e) => e.ty,
            HoleEnclosingExpr::Matcher(e) => e.ty,
            HoleEnclosingExpr::BRecStepImpl(e) => e.ty,
            HoleEnclosingExpr::Block(e) => e.ty,
            HoleEnclosingExpr::Match(e) => e.ty,
            HoleEnclosingExpr::StructCarrier(e) => e.ty,
        }
    }

    /// Primary ADT `DefId` of the enclosing carrier expression.
    pub fn def_id(&self) -> DefId {
        match self {
            HoleEnclosingExpr::ZfnApp(e) => e.def_id,
            HoleEnclosingExpr::MatchArm(e) => e.def_id,
            HoleEnclosingExpr::PiMotiveStep(e) => e.def_id,
            HoleEnclosingExpr::Matcher(e) => e.def_id,
            HoleEnclosingExpr::BRecStepImpl(e) => e.def_id,
            HoleEnclosingExpr::Block(e) => e.def_id,
            HoleEnclosingExpr::Match(e) => e.def_id,
            HoleEnclosingExpr::StructCarrier(e) => e.def_id,
        }
    }
}

/// A named typed hole expression (`<zfn>::holes::<name>::Hole<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoleExpr<'tcx> {
    /// The `Hole<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Hole` struct `DefId`.
    pub def_id: DefId,
    /// Hole identifier (`name` from `?name`).
    pub name: Symbol,
    /// Enclosing `zfn` term token (`super::super::AsTerm`).
    pub owner: ZfnTermExpr<'tcx>,
    /// Directly enclosing carrier expression (`IsHoleEnclosingKind`).
    pub enclosing: Box<HoleEnclosingExpr<'tcx>>,
}

/// An `elim::large::SortBump<...>` lifted universe sort former belonging to `dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortBumpExpr<'tcx> {
    /// The `SortBump<...>` type.
    pub ty: Ty<'tcx>,
    /// The `SortBump` struct `DefId`.
    pub def_id: DefId,
    /// Owning domain type former.
    pub dom: DomainTypeExpr<'tcx>,
}

/// An `elim::large::SortWrap<..., OutTy>` Tarski wrapper belonging to `dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortWrapExpr<'tcx> {
    /// The `SortWrap<...>` type.
    pub ty: Ty<'tcx>,
    /// The `SortWrap` struct `DefId`.
    pub def_id: DefId,
    /// Owning domain type former.
    pub dom: DomainTypeExpr<'tcx>,
}

/// An `elim::large::DefaultMotive<...>` constant large motive belonging to `dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefaultMotiveExpr<'tcx> {
    /// The `DefaultMotive<...>` type.
    pub ty: Ty<'tcx>,
    /// The `DefaultMotive` struct `DefId`.
    pub def_id: DefId,
    /// Owning domain type former.
    pub dom: DomainTypeExpr<'tcx>,
}

/// A `below::BelowLargeMatcher<M>` course-of-values type matcher belonging to `dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BelowLargeMatcherExpr<'tcx> {
    /// The `BelowLargeMatcher<...>` type.
    pub ty: Ty<'tcx>,
    /// The `BelowLargeMatcher` struct `DefId`.
    pub def_id: DefId,
    /// Owning `zenum` type former.
    pub dom: ZenumTypeExpr<'tcx>,
}

/// A `below::BRecMotive<M, ...>` pair motive belonging to `dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BRecMotiveExpr<'tcx> {
    /// The `BRecMotive<...>` type.
    pub ty: Ty<'tcx>,
    /// The `BRecMotive` struct `DefId`.
    pub def_id: DefId,
    /// Owning `zenum` type former.
    pub dom: ZenumTypeExpr<'tcx>,
}

/// A `below::BRecMatcher<F>` course-of-values matcher belonging to `dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BRecMatcherExpr<'tcx> {
    /// The `BRecMatcher<...>` type.
    pub ty: Ty<'tcx>,
    /// The `BRecMatcher` struct `DefId`.
    pub def_id: DefId,
    /// Owning `zenum` type former.
    pub dom: ZenumTypeExpr<'tcx>,
}

/// A `_match_k::MotiveFam<...>` adapter implementing `below::MotiveFamily`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BelowMotiveFamilyExpr<'tcx> {
    /// The `MotiveFam<...>` type.
    pub ty: Ty<'tcx>,
    /// The `MotiveFam` struct `DefId`.
    pub def_id: DefId,
    /// Associated match motive (carrying the owning `zenum` domain).
    pub motive: MotiveExpr<'tcx>,
}

/// A `_match_k::StepImpl<...>` record implementing `below::BRecStep`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BRecStepImplExpr<'tcx> {
    /// The `StepImpl<...>` type.
    pub ty: Ty<'tcx>,
    /// The `StepImpl` struct `DefId`.
    pub def_id: DefId,
    /// Associated match motive (carrying the owning `zenum` domain).
    pub motive: MotiveExpr<'tcx>,
}

/// Kernel `Dtt::BelowPairType<A, B>` course-of-values pair type former.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BelowPairTypeExpr<'tcx> {
    /// The `BelowPairType<...>` type.
    pub ty: Ty<'tcx>,
    /// The `BelowPairType` struct `DefId`.
    pub def_id: DefId,
}

/// Kernel `Dtt::BelowPair<Fst, Snd>` course-of-values pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BelowPairExpr<'tcx> {
    /// The `BelowPair<...>` type.
    pub ty: Ty<'tcx>,
    /// The `BelowPair` struct `DefId`.
    pub def_id: DefId,
}

/// Kernel `Dtt::BelowEntry<SubTerm, Ans>` lookup tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BelowEntryExpr<'tcx> {
    /// The `BelowEntry<...>` type.
    pub ty: Ty<'tcx>,
    /// The `BelowEntry` struct `DefId`.
    pub def_id: DefId,
}

/// Deep-embedded, statically type-safe mirror of all 32 `Dtt::ExprKind` variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind<'tcx> {
    /// `zenum` type former (`Dom::AsType<...>`).
    Zenum(ZenumTypeExpr<'tcx>),
    /// `zenum` constructor (`Dom::Ctor<...>`).
    ZenumCtor(ZenumCtorExpr<'tcx>),
    /// `zstruct` type former (`Dom::AsType<...>`).
    Zstruct(ZstructTypeExpr<'tcx>),
    /// `zstruct` data carrier (`Dom::Data<..., I>`) or nominal field projection.
    ZstructData(ZstructDataExpr<'tcx>),
    /// `decl zfn` Pi type former (`Sig::AsType<...>`).
    Pi(PiTypeExpr<'tcx>),
    /// `decl zfn` lambda value (`Sig::Lambda<..., I>`).
    PiLambda(PiLambdaExpr<'tcx>),
    /// Function term token (`AsTerm`, constructor lambda token).
    Zfn(ZfnTermExpr<'tcx>),
    /// Unevaluated `zfn` application (`Fn<...>`).
    ZfnApp(ZfnAppExpr<'tcx>),
    /// Higher-order Pi application (`Sig::App<...>`).
    PiApp(PiAppExpr<'tcx>),
    /// Eliminator motive (`_match_k::Motive<...>`).
    Motive(MotiveExpr<'tcx>),
    /// Eliminator matcher (`_match_k::Matcher<...>`).
    Matcher(MatcherExpr<'tcx>),
    /// Match arm carrier (`_match_k::Arm{Ctor}<...>`).
    MatchArm(MatchArmExpr<'tcx>),
    /// Inline struct-literal carrier (`_struct_k::Carrier<...>`).
    StructCarrier(StructCarrierExpr<'tcx>),
    /// Compute-block carrier (`_block_k::Block<...>`).
    Block(BlockExpr<'tcx>),
    /// Nested match carrier (`_match_k::Match<...>`).
    Match(MatchExpr<'tcx>),
    /// Pi-motive per-constructor arm step carrier (`_match_0::Step_<Ctor>`).
    PiMotiveStep(PiMotiveStepExpr<'tcx>),
    /// Pi-motive per-constructor lambda witness (`_match_0::Lam_<Ctor>`).
    PiMotiveLam(PiMotiveLamExpr<'tcx>),
    /// Match motive type former (`_match_k::MatchAsType`).
    MatchAsType(MatchAsTypeExpr<'tcx>),
    /// Type-returning clause-function sort (`__du_t3_compute_<Fn>::TypeSort`).
    TypeSort(TypeSortExpr<'tcx>),
    /// Erased index argument slot placeholder (`Dtt::ExprKind::IndexPlaceholder`).
    IndexPlaceholder(IndexPlaceholderExpr<'tcx>),
    /// Named typed hole (`<zfn>::holes::<name>::Hole<...>`).
    Hole(HoleExpr<'tcx>),
    /// Large-elimination lifted universe sort former (`elim::large::SortBump<...>`).
    SortBump(SortBumpExpr<'tcx>),
    /// Large-elimination Tarski wrapper (`elim::large::SortWrap<..., OutTy>`).
    SortWrap(SortWrapExpr<'tcx>),
    /// Large-elimination default motive (`elim::large::DefaultMotive<...>`).
    DefaultMotive(DefaultMotiveExpr<'tcx>),
    /// Course-of-values `below::BelowLargeMatcher<M>`.
    BelowLargeMatcher(BelowLargeMatcherExpr<'tcx>),
    /// Course-of-values `below::BRecMotive<M, ...>`.
    BRecMotive(BRecMotiveExpr<'tcx>),
    /// Course-of-values `below::BRecMatcher<F>`.
    BRecMatcher(BRecMatcherExpr<'tcx>),
    /// Course-of-values `_match_k::MotiveFam<...>` adapter.
    BelowMotiveFamily(BelowMotiveFamilyExpr<'tcx>),
    /// Course-of-values `_match_k::StepImpl<...>` record.
    BRecStepImpl(BRecStepImplExpr<'tcx>),
    /// Kernel `Dtt::BelowPairType<A, B>`.
    BelowPairType(BelowPairTypeExpr<'tcx>),
    /// Kernel `Dtt::BelowPair<Fst, Snd>`.
    BelowPair(BelowPairExpr<'tcx>),
    /// Kernel `Dtt::BelowEntry<SubTerm, Ans>`.
    BelowEntry(BelowEntryExpr<'tcx>),
}

impl<'tcx> ExprKind<'tcx> {
    /// The underlying `Ty<'tcx>` of this classified expression.
    pub fn ty(&self) -> Ty<'tcx> {
        match self {
            ExprKind::Zenum(e) => e.ty,
            ExprKind::ZenumCtor(e) => e.ty,
            ExprKind::Zstruct(e) => e.ty,
            ExprKind::ZstructData(e) => e.ty,
            ExprKind::Pi(e) => e.ty,
            ExprKind::PiLambda(e) => e.ty,
            ExprKind::Zfn(e) => e.ty,
            ExprKind::ZfnApp(e) => e.ty,
            ExprKind::PiApp(e) => e.ty,
            ExprKind::Motive(e) => e.ty,
            ExprKind::Matcher(e) => e.ty,
            ExprKind::MatchArm(e) => e.ty,
            ExprKind::StructCarrier(e) => e.ty,
            ExprKind::Block(e) => e.ty,
            ExprKind::Match(e) => e.ty,
            ExprKind::PiMotiveStep(e) => e.ty,
            ExprKind::PiMotiveLam(e) => e.ty,
            ExprKind::MatchAsType(e) => e.ty,
            ExprKind::TypeSort(e) => e.ty,
            ExprKind::IndexPlaceholder(e) => e.ty,
            ExprKind::Hole(e) => e.ty,
            ExprKind::SortBump(e) => e.ty,
            ExprKind::SortWrap(e) => e.ty,
            ExprKind::DefaultMotive(e) => e.ty,
            ExprKind::BelowLargeMatcher(e) => e.ty,
            ExprKind::BRecMotive(e) => e.ty,
            ExprKind::BRecMatcher(e) => e.ty,
            ExprKind::BelowMotiveFamily(e) => e.ty,
            ExprKind::BRecStepImpl(e) => e.ty,
            ExprKind::BelowPairType(e) => e.ty,
            ExprKind::BelowPair(e) => e.ty,
            ExprKind::BelowEntry(e) => e.ty,
        }
    }

    /// The primary ADT `DefId` of this classified expression.
    pub fn def_id(&self) -> DefId {
        match self {
            ExprKind::Zenum(e) => e.def_id,
            ExprKind::ZenumCtor(e) => e.def_id,
            ExprKind::Zstruct(e) => e.def_id,
            ExprKind::ZstructData(e) => e.def_id,
            ExprKind::Pi(e) => e.def_id,
            ExprKind::PiLambda(e) => e.def_id,
            ExprKind::Zfn(e) => e.def_id,
            ExprKind::ZfnApp(e) => e.def_id,
            ExprKind::PiApp(e) => e.def_id,
            ExprKind::Motive(e) => e.def_id,
            ExprKind::Matcher(e) => e.def_id,
            ExprKind::MatchArm(e) => e.def_id,
            ExprKind::StructCarrier(e) => e.def_id,
            ExprKind::Block(e) => e.def_id,
            ExprKind::Match(e) => e.def_id,
            ExprKind::PiMotiveStep(e) => e.def_id,
            ExprKind::PiMotiveLam(e) => e.def_id,
            ExprKind::MatchAsType(e) => e.def_id,
            ExprKind::TypeSort(e) => e.def_id,
            ExprKind::IndexPlaceholder(e) => e.def_id,
            ExprKind::Hole(e) => e.def_id,
            ExprKind::SortBump(e) => e.def_id,
            ExprKind::SortWrap(e) => e.def_id,
            ExprKind::DefaultMotive(e) => e.def_id,
            ExprKind::BelowLargeMatcher(e) => e.def_id,
            ExprKind::BRecMotive(e) => e.def_id,
            ExprKind::BRecMatcher(e) => e.def_id,
            ExprKind::BelowMotiveFamily(e) => e.def_id,
            ExprKind::BRecStepImpl(e) => e.def_id,
            ExprKind::BelowPairType(e) => e.def_id,
            ExprKind::BelowPair(e) => e.def_id,
            ExprKind::BelowEntry(e) => e.def_id,
        }
    }

    /// Narrow to [`ZenumTypeExpr`].
    pub(super) fn into_zenum(self) -> Option<ZenumTypeExpr<'tcx>> {
        match self {
            ExprKind::Zenum(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`ZstructTypeExpr`].
    pub(super) fn into_zstruct(self) -> Option<ZstructTypeExpr<'tcx>> {
        match self {
            ExprKind::Zstruct(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`PiTypeExpr`].
    pub(super) fn into_pi(self) -> Option<PiTypeExpr<'tcx>> {
        match self {
            ExprKind::Pi(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`DomainTypeExpr`] (`IsDomainKind`).
    pub(super) fn into_domain(self) -> Option<DomainTypeExpr<'tcx>> {
        match self {
            ExprKind::Zenum(e) => Some(DomainTypeExpr::Zenum(e)),
            ExprKind::Zstruct(e) => Some(DomainTypeExpr::Zstruct(e)),
            ExprKind::Pi(e) => Some(DomainTypeExpr::Pi(e)),
            _ => None,
        }
    }

    /// Narrow to [`ZfnTermExpr`].
    pub(super) fn into_zfn_term(self) -> Option<ZfnTermExpr<'tcx>> {
        match self {
            ExprKind::Zfn(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`MotiveExpr`].
    pub(super) fn into_motive(self) -> Option<MotiveExpr<'tcx>> {
        match self {
            ExprKind::Motive(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`MotiveLikeExpr`] (`IsMotiveKind`).
    pub(super) fn into_motive_like(self) -> Option<MotiveLikeExpr<'tcx>> {
        match self {
            ExprKind::Motive(e) => Some(MotiveLikeExpr::Motive(e)),
            ExprKind::DefaultMotive(e) => Some(MotiveLikeExpr::DefaultMotive(e)),
            ExprKind::BRecMotive(e) => Some(MotiveLikeExpr::BRecMotive(e)),
            _ => None,
        }
    }

    /// Narrow to [`MatcherLikeExpr`] (`IsMatcherKind`).
    pub(super) fn into_matcher_like(self) -> Option<MatcherLikeExpr<'tcx>> {
        match self {
            ExprKind::Matcher(e) => Some(MatcherLikeExpr::Matcher(e)),
            ExprKind::BRecStepImpl(e) => Some(MatcherLikeExpr::BRecStepImpl(e)),
            _ => None,
        }
    }

    /// Narrow to [`HoleEnclosingExpr`] (`IsHoleEnclosingKind`).
    pub(super) fn into_hole_enclosing(self) -> Option<HoleEnclosingExpr<'tcx>> {
        match self {
            ExprKind::ZfnApp(e) => Some(HoleEnclosingExpr::ZfnApp(e)),
            ExprKind::MatchArm(e) => Some(HoleEnclosingExpr::MatchArm(e)),
            ExprKind::PiMotiveStep(e) => Some(HoleEnclosingExpr::PiMotiveStep(e)),
            ExprKind::Matcher(e) => Some(HoleEnclosingExpr::Matcher(e)),
            ExprKind::BRecStepImpl(e) => Some(HoleEnclosingExpr::BRecStepImpl(e)),
            ExprKind::Block(e) => Some(HoleEnclosingExpr::Block(e)),
            ExprKind::Match(e) => Some(HoleEnclosingExpr::Match(e)),
            ExprKind::StructCarrier(e) => Some(HoleEnclosingExpr::StructCarrier(e)),
            _ => None,
        }
    }
}
