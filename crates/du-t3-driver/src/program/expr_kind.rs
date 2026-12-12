//! Deep-embedded, statically type-safe mirror of `du_t3_core::Dtt::ExprKind`.
//!
//! Every one of the 17 relational constructors carries typed child structs
//! mirroring the exact kernel bounds (`IsDomainKind`, `Motive<Dom>`,
//! `Matcher<Dom, Motive<Dom>>`, `MatchArm<Dom, M, Matcher<Dom, M>>`,
//! `Block<Fn>`, `Hole<Fn>`, ...). No untyped `Ty<'tcx>` child fields exist in
//! [`ExprKind`].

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

/// An unevaluated standalone `zfn` application (`Fn::App<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZfnAppExpr<'tcx> {
    /// The `App<...>` type.
    pub ty: Ty<'tcx>,
    /// The `App` struct `DefId`.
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

/// An ad-hoc signature attachment adapter (`adapters::pi_<hash>::Adapter<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiAdapterExpr<'tcx> {
    /// The `Adapter<...>` type.
    pub ty: Ty<'tcx>,
    /// The `Adapter` struct `DefId`.
    pub def_id: DefId,
    /// Target `decl zfn` Pi type former.
    pub sig: PiTypeExpr<'tcx>,
    /// Attached function term token or named handle.
    pub fn_term: ZfnTermExpr<'tcx>,
}

/// An eliminator motive expression (`Motive<...>` or `ApplyMotive<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MotiveExpr<'tcx> {
    /// The motive type.
    pub ty: Ty<'tcx>,
    /// The motive struct `DefId`.
    pub def_id: DefId,
    /// Eliminated domain type former (`IsDomainKind`).
    pub dom: DomainTypeExpr<'tcx>,
}

/// An eliminator matcher expression (`Matcher<...>` or `ApplyMatcher<...>`).
///
/// The invariant `dom == motive.dom` is verified during decoding, so the domain
/// is accessed through `self.motive.dom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatcherExpr<'tcx> {
    /// The matcher type.
    pub ty: Ty<'tcx>,
    /// The matcher struct `DefId`.
    pub def_id: DefId,
    /// Associated motive expression (which carries the eliminated domain).
    pub motive: MotiveExpr<'tcx>,
}

impl<'tcx> MatcherExpr<'tcx> {
    /// The eliminated domain type former.
    pub fn dom(&self) -> &DomainTypeExpr<'tcx> {
        &self.motive.dom
    }
}

/// A match arm carrier expression (`_match_k::Arm{Ctor}<...>`).
///
/// The invariants `dom == matcher.motive.dom` and `motive == matcher.motive`
/// are verified during decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchArmExpr<'tcx> {
    /// The arm carrier type.
    pub ty: Ty<'tcx>,
    /// The `Arm{Ctor}` struct `DefId`.
    pub def_id: DefId,
    /// Associated matcher expression (which carries motive and domain).
    pub matcher: MatcherExpr<'tcx>,
}

impl<'tcx> MatchArmExpr<'tcx> {
    /// The associated motive expression.
    pub fn motive(&self) -> &MotiveExpr<'tcx> {
        &self.matcher.motive
    }

    /// The eliminated domain type former.
    pub fn dom(&self) -> &DomainTypeExpr<'tcx> {
        &self.matcher.motive.dom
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

/// A compute-block capture carrier expression (`_block_k::LocalCapture<...>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockExpr<'tcx> {
    /// The `LocalCapture<...>` type.
    pub ty: Ty<'tcx>,
    /// The `LocalCapture` struct `DefId`.
    pub def_id: DefId,
    /// Enclosing `zfn` term token (`__fn::AsTerm`).
    pub owner: ZfnTermExpr<'tcx>,
}

/// An internal synthetic motive type former (`MatchAsType`, `ApplyAsType`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternalTypeExpr<'tcx> {
    /// The internal type former.
    pub ty: Ty<'tcx>,
    /// The struct `DefId`.
    pub def_id: DefId,
}

/// Closed union of the five expression kinds that can directly enclose a named
/// typed hole, mirroring `du_t3_core::Dtt::ExprKind::IsHoleEnclosingKind`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoleEnclosingExpr<'tcx> {
    /// Direct body of a `zfn` (`__fn::App<...>`).
    ZfnApp(ZfnAppExpr<'tcx>),
    /// Specific match arm carrier (`_match_k::Arm{Ctor}<...>`).
    MatchArm(MatchArmExpr<'tcx>),
    /// Match scrutinee (`_match_k::Matcher<...>`).
    Matcher(MatcherExpr<'tcx>),
    /// Compute block (`_block_k::LocalCapture<...>`).
    Block(BlockExpr<'tcx>),
    /// Inline struct-literal carrier (`_struct_k::Carrier<...>`).
    StructCarrier(StructCarrierExpr<'tcx>),
}

impl<'tcx> HoleEnclosingExpr<'tcx> {
    /// Underlying `Ty<'tcx>` of the enclosing carrier expression.
    pub fn ty(&self) -> Ty<'tcx> {
        match self {
            HoleEnclosingExpr::ZfnApp(e) => e.ty,
            HoleEnclosingExpr::MatchArm(e) => e.ty,
            HoleEnclosingExpr::Matcher(e) => e.ty,
            HoleEnclosingExpr::Block(e) => e.ty,
            HoleEnclosingExpr::StructCarrier(e) => e.ty,
        }
    }

    /// Primary ADT `DefId` of the enclosing carrier expression.
    pub fn def_id(&self) -> DefId {
        match self {
            HoleEnclosingExpr::ZfnApp(e) => e.def_id,
            HoleEnclosingExpr::MatchArm(e) => e.def_id,
            HoleEnclosingExpr::Matcher(e) => e.def_id,
            HoleEnclosingExpr::Block(e) => e.def_id,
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

/// Deep-embedded, statically type-safe mirror of all 17 `Dtt::ExprKind` variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExprKind<'tcx> {
    /// `zenum` type former (`Dom::AsType<...>`).
    Zenum(ZenumTypeExpr<'tcx>),
    /// `zenum` constructor (`Dom::Ctor<...>`).
    ZenumCtor(ZenumCtorExpr<'tcx>),
    /// `zstruct` type former (`Dom::AsType<...>`).
    Zstruct(ZstructTypeExpr<'tcx>),
    /// `zstruct` data carrier (`Dom::Data<..., I>`).
    ZstructData(ZstructDataExpr<'tcx>),
    /// `decl zfn` Pi type former (`Sig::AsType<...>`).
    Pi(PiTypeExpr<'tcx>),
    /// `decl zfn` lambda value (`Sig::Lambda<..., I>`).
    PiLambda(PiLambdaExpr<'tcx>),
    /// Function term token (`Fn::AsTerm`, named attachment handle).
    Zfn(ZfnTermExpr<'tcx>),
    /// Unevaluated `zfn` application (`Fn::App<...>`).
    ZfnApp(ZfnAppExpr<'tcx>),
    /// Higher-order Pi application (`Sig::App<...>`).
    PiApp(PiAppExpr<'tcx>),
    /// Ad-hoc attachment adapter (`adapters::pi_<hash>::Adapter<...>`).
    PiAdapter(PiAdapterExpr<'tcx>),
    /// Eliminator motive (`Motive<...>`, `ApplyMotive<...>`).
    Motive(MotiveExpr<'tcx>),
    /// Eliminator matcher (`Matcher<...>`, `ApplyMatcher<...>`).
    Matcher(MatcherExpr<'tcx>),
    /// Match arm carrier (`_match_k::Arm{Ctor}<...>`).
    MatchArm(MatchArmExpr<'tcx>),
    /// Inline struct-literal carrier (`_struct_k::Carrier<...>`).
    StructCarrier(StructCarrierExpr<'tcx>),
    /// Compute-block capture carrier (`_block_k::LocalCapture<...>`).
    Block(BlockExpr<'tcx>),
    /// Internal synthetic motive type former (`MatchAsType`, `ApplyAsType`).
    InternalType(InternalTypeExpr<'tcx>),
    /// Named typed hole (`<zfn>::holes::<name>::Hole<...>`).
    Hole(HoleExpr<'tcx>),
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
            ExprKind::PiAdapter(e) => e.ty,
            ExprKind::Motive(e) => e.ty,
            ExprKind::Matcher(e) => e.ty,
            ExprKind::MatchArm(e) => e.ty,
            ExprKind::StructCarrier(e) => e.ty,
            ExprKind::Block(e) => e.ty,
            ExprKind::InternalType(e) => e.ty,
            ExprKind::Hole(e) => e.ty,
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
            ExprKind::PiAdapter(e) => e.def_id,
            ExprKind::Motive(e) => e.def_id,
            ExprKind::Matcher(e) => e.def_id,
            ExprKind::MatchArm(e) => e.def_id,
            ExprKind::StructCarrier(e) => e.def_id,
            ExprKind::Block(e) => e.def_id,
            ExprKind::InternalType(e) => e.def_id,
            ExprKind::Hole(e) => e.def_id,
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

    /// Narrow to [`MatcherExpr`].
    pub(super) fn into_matcher(self) -> Option<MatcherExpr<'tcx>> {
        match self {
            ExprKind::Matcher(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`HoleEnclosingExpr`] (`IsHoleEnclosingKind`).
    pub(super) fn into_hole_enclosing(self) -> Option<HoleEnclosingExpr<'tcx>> {
        match self {
            ExprKind::ZfnApp(e) => Some(HoleEnclosingExpr::ZfnApp(e)),
            ExprKind::MatchArm(e) => Some(HoleEnclosingExpr::MatchArm(e)),
            ExprKind::Matcher(e) => Some(HoleEnclosingExpr::Matcher(e)),
            ExprKind::Block(e) => Some(HoleEnclosingExpr::Block(e)),
            ExprKind::StructCarrier(e) => Some(HoleEnclosingExpr::StructCarrier(e)),
            _ => None,
        }
    }
}
