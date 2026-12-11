//! Deep-embedded, statically type-safe mirror of `du_t3_core::Dtt::ExprKind`.
//!
//! Every one of the 17 relational constructors carries typed child structs
//! mirroring the exact kernel bounds (`IsDomainKind`, `Motive<Dom>`,
//! `Matcher<Dom, Motive<Dom>>`, `MatchArm<Dom, M, Matcher<Dom, M>>`,
//! `Block<Fn>`, `Hole<Fn>`, ...). No untyped `Ty<'tcx>` child fields exist in
//! [`ExprKind`].

#![allow(dead_code)]

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;

use super::ids::{DeclZfnId, DomainId, ZenumId, ZfnId, ZfnTarget, ZstructId};
use super::types::KernelDefs;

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
    fn into_zenum(self) -> Option<ZenumTypeExpr<'tcx>> {
        match self {
            ExprKind::Zenum(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`ZstructTypeExpr`].
    fn into_zstruct(self) -> Option<ZstructTypeExpr<'tcx>> {
        match self {
            ExprKind::Zstruct(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`PiTypeExpr`].
    fn into_pi(self) -> Option<PiTypeExpr<'tcx>> {
        match self {
            ExprKind::Pi(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`DomainTypeExpr`] (`IsDomainKind`).
    fn into_domain(self) -> Option<DomainTypeExpr<'tcx>> {
        match self {
            ExprKind::Zenum(e) => Some(DomainTypeExpr::Zenum(e)),
            ExprKind::Zstruct(e) => Some(DomainTypeExpr::Zstruct(e)),
            ExprKind::Pi(e) => Some(DomainTypeExpr::Pi(e)),
            _ => None,
        }
    }

    /// Narrow to [`ZfnTermExpr`].
    fn into_zfn_term(self) -> Option<ZfnTermExpr<'tcx>> {
        match self {
            ExprKind::Zfn(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`MotiveExpr`].
    fn into_motive(self) -> Option<MotiveExpr<'tcx>> {
        match self {
            ExprKind::Motive(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`MatcherExpr`].
    fn into_matcher(self) -> Option<MatcherExpr<'tcx>> {
        match self {
            ExprKind::Matcher(e) => Some(e),
            _ => None,
        }
    }

    /// Narrow to [`HoleEnclosingExpr`] (`IsHoleEnclosingKind`).
    fn into_hole_enclosing(self) -> Option<HoleEnclosingExpr<'tcx>> {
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

/// Resolve the owning domain module `DefId` of a `formation::AsType` struct
/// (handling both `{Dom}::formation::AsType` and any direct `{Dom}::AsType`).
fn domain_mod_of_as_type(tcx: TyCtxt<'_>, as_type_did: DefId) -> DefId {
    let parent = tcx.parent(as_type_did);
    if tcx
        .opt_item_name(parent)
        .is_some_and(|n| n.as_str() == "formation")
    {
        tcx.parent(parent)
    } else {
        parent
    }
}

/// Resolve a `Dtt::ExprKind::Zfn` struct `DefId` into [`ZfnTarget`].
fn zfn_target_of(tcx: TyCtxt<'_>, def_id: DefId) -> ZfnTarget {
    if tcx
        .opt_item_name(def_id)
        .is_some_and(|n| n.as_str() == "AsTerm")
        && tcx.def_kind(tcx.parent(def_id)) == DefKind::Mod
    {
        ZfnTarget::Standalone(ZfnId(tcx.parent(def_id)))
    } else {
        ZfnTarget::NamedHandle(def_id)
    }
}

/// Resolve the surface hole name `<name>` from `<zfn>::holes::<name>::Hole`.
fn hole_name_of(tcx: TyCtxt<'_>, hole_def_id: DefId) -> Symbol {
    tcx.opt_item_name(tcx.parent(hole_def_id))
        .unwrap_or_else(|| tcx.item_name(hole_def_id))
}

/// Raw `impl Dtt::Expr` entry indexed by `self_adt.did()` for fast Phase 1
/// decoding without redundant solver invocations.
pub(super) type RawExprMap<'tcx> = HashMap<DefId, (DefId, Ty<'tcx>, Ty<'tcx>)>;

/// Decode one `(self_ty, kind_ty)` pair recursively into a full deep-embedded
/// [`ExprKind`] tree, using `raw_map` when present and falling back to
/// `normalize_ty` in `param_env` otherwise.
fn decode_tree<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    param_env: ty::ParamEnv<'tcx>,
    raw_map: Option<&RawExprMap<'tcx>>,
    self_ty: Ty<'tcx>,
    kind_ty: Ty<'tcx>,
    visited: &mut Vec<Ty<'tcx>>,
) -> Option<ExprKind<'tcx>> {
    let TyKind::Adt(self_adt, _) = self_ty.kind() else {
        return None;
    };
    let def_id = self_adt.did();
    let TyKind::Adt(kind_adt, kind_args) = kind_ty.kind() else {
        return None;
    };
    let kdid = kind_adt.did();
    let mut tys = kind_args.types();

    let mut classify_child = |child_ty: Ty<'tcx>| -> Option<ExprKind<'tcx>> {
        classify_inner(tcx, kernel, param_env, raw_map, child_ty, visited)
    };

    if kdid == kernel.expr_kind_zenum {
        let mod_id = ZenumId(domain_mod_of_as_type(tcx, def_id));
        Some(ExprKind::Zenum(ZenumTypeExpr {
            ty: self_ty,
            def_id,
            mod_id,
        }))
    } else if kdid == kernel.expr_kind_zenum_ctor {
        let of = classify_child(tys.next()?)?.into_zenum()?;
        Some(ExprKind::ZenumCtor(ZenumCtorExpr {
            ty: self_ty,
            def_id,
            of,
        }))
    } else if kdid == kernel.expr_kind_zstruct {
        let mod_id = ZstructId(domain_mod_of_as_type(tcx, def_id));
        Some(ExprKind::Zstruct(ZstructTypeExpr {
            ty: self_ty,
            def_id,
            mod_id,
        }))
    } else if kdid == kernel.expr_kind_zstruct_data {
        let of = classify_child(tys.next()?)?.into_zstruct()?;
        Some(ExprKind::ZstructData(ZstructDataExpr {
            ty: self_ty,
            def_id,
            of,
        }))
    } else if kdid == kernel.expr_kind_pi {
        let mod_id = DeclZfnId(domain_mod_of_as_type(tcx, def_id));
        Some(ExprKind::Pi(PiTypeExpr {
            ty: self_ty,
            def_id,
            mod_id,
        }))
    } else if kdid == kernel.expr_kind_pi_lambda {
        let of = classify_child(tys.next()?)?.into_pi()?;
        Some(ExprKind::PiLambda(PiLambdaExpr {
            ty: self_ty,
            def_id,
            of,
        }))
    } else if kdid == kernel.expr_kind_zfn {
        let target = zfn_target_of(tcx, def_id);
        Some(ExprKind::Zfn(ZfnTermExpr {
            ty: self_ty,
            def_id,
            target,
        }))
    } else if kdid == kernel.expr_kind_zfn_app {
        let fn_term = classify_child(tys.next()?)?.into_zfn_term()?;
        Some(ExprKind::ZfnApp(ZfnAppExpr {
            ty: self_ty,
            def_id,
            fn_term,
        }))
    } else if kdid == kernel.expr_kind_pi_app {
        let sig = classify_child(tys.next()?)?.into_pi()?;
        Some(ExprKind::PiApp(PiAppExpr {
            ty: self_ty,
            def_id,
            sig,
        }))
    } else if kdid == kernel.expr_kind_pi_adapter {
        let sig = classify_child(tys.next()?)?.into_pi()?;
        let fn_term = classify_child(tys.next()?)?.into_zfn_term()?;
        Some(ExprKind::PiAdapter(PiAdapterExpr {
            ty: self_ty,
            def_id,
            sig,
            fn_term,
        }))
    } else if kdid == kernel.expr_kind_motive {
        let dom = classify_child(tys.next()?)?.into_domain()?;
        Some(ExprKind::Motive(MotiveExpr {
            ty: self_ty,
            def_id,
            dom,
        }))
    } else if kdid == kernel.expr_kind_matcher {
        let dom = classify_child(tys.next()?)?.into_domain()?;
        let motive = classify_child(tys.next()?)?.into_motive()?;
        if dom.domain_id() != motive.dom.domain_id() || dom.def_id() != motive.dom.def_id() {
            return None;
        }
        Some(ExprKind::Matcher(MatcherExpr {
            ty: self_ty,
            def_id,
            motive,
        }))
    } else if kdid == kernel.expr_kind_match_arm {
        let dom = classify_child(tys.next()?)?.into_domain()?;
        let motive = classify_child(tys.next()?)?.into_motive()?;
        let matcher = classify_child(tys.next()?)?.into_matcher()?;
        if dom.domain_id() != motive.dom.domain_id()
            || dom.domain_id() != matcher.motive.dom.domain_id()
            || motive.def_id != matcher.motive.def_id
        {
            return None;
        }
        Some(ExprKind::MatchArm(MatchArmExpr {
            ty: self_ty,
            def_id,
            matcher,
        }))
    } else if kdid == kernel.expr_kind_struct_carrier {
        let of = classify_child(tys.next()?)?.into_zstruct()?;
        Some(ExprKind::StructCarrier(StructCarrierExpr {
            ty: self_ty,
            def_id,
            of,
        }))
    } else if kdid == kernel.expr_kind_block {
        let owner = classify_child(tys.next()?)?.into_zfn_term()?;
        Some(ExprKind::Block(BlockExpr {
            ty: self_ty,
            def_id,
            owner,
        }))
    } else if kdid == kernel.expr_kind_internal_type {
        Some(ExprKind::InternalType(InternalTypeExpr {
            ty: self_ty,
            def_id,
        }))
    } else if kdid == kernel.expr_kind_hole {
        let owner = classify_child(tys.next()?)?.into_zfn_term()?;
        let enclosing = classify_child(tys.next()?)?.into_hole_enclosing()?;
        let name = hole_name_of(tcx, def_id);
        Some(ExprKind::Hole(HoleExpr {
            ty: self_ty,
            def_id,
            name,
            owner,
            enclosing: Box::new(enclosing),
        }))
    } else {
        None
    }
}

/// Recursive classifier with a visited-`Ty` cycle guard.
fn classify_inner<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    param_env: ty::ParamEnv<'tcx>,
    raw_map: Option<&RawExprMap<'tcx>>,
    raw_ty: Ty<'tcx>,
    visited: &mut Vec<Ty<'tcx>>,
) -> Option<ExprKind<'tcx>> {
    let ty = if compat::as_projection(raw_ty).is_some() {
        compat::normalize_ty(tcx, param_env, raw_ty)
    } else {
        raw_ty
    };
    if visited.contains(&ty) {
        return None;
    }
    visited.push(ty);

    let result = if let (Some(map), TyKind::Adt(adt, _)) = (raw_map, ty.kind()) {
        if let Some(&(_, _, kind_ty)) = map.get(&adt.did()) {
            decode_tree(tcx, kernel, param_env, raw_map, ty, kind_ty, visited)
        } else {
            let proj = compat::new_projection(tcx, kernel.expr_kind_assoc, ty);
            let norm_kind = compat::normalize_ty(tcx, param_env, proj);
            decode_tree(tcx, kernel, param_env, raw_map, ty, norm_kind, visited)
        }
    } else {
        let proj = compat::new_projection(tcx, kernel.expr_kind_assoc, ty);
        let norm_kind = compat::normalize_ty(tcx, param_env, proj);
        decode_tree(tcx, kernel, param_env, raw_map, ty, norm_kind, visited)
    };

    visited.pop();
    result
}

/// Fast Phase 1 decode using the pre-scanned `raw_map` of `impl Dtt::Expr`
/// items (no redundant trait-solver calls for concrete ADT children).
pub(super) fn decode_raw_expr<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    raw_map: &RawExprMap<'tcx>,
    impl_def_id: DefId,
    self_ty: Ty<'tcx>,
    kind_ty: Ty<'tcx>,
) -> Option<ExprKind<'tcx>> {
    let mut visited = vec![self_ty];
    let env = compat::explicit_param_env(tcx, impl_def_id);
    decode_tree(tcx, kernel, env, Some(raw_map), self_ty, kind_ty, &mut visited)
}

/// Classify any `Ty<'tcx>` by normalizing `<ty as du_t3_core::Expr>::__DttExprKind`
/// in `param_env` and recursively decoding its full deep-embedded [`ExprKind`]
/// tree down to the leaves.
pub fn classify_expr_kind<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<ExprKind<'tcx>> {
    let mut visited = Vec::new();
    classify_inner(tcx, kernel, param_env, None, ty, &mut visited)
}
