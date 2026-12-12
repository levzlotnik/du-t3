//! Pure, zero-`&mut` decoders (`ExprDecode`, `ExprView`) for all 17
//! `du_t3_core::Dtt::ExprKind` constructors.

use std::collections::HashMap;

use rustc_hir::def::DefKind;
use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind};
use rustc_span::Symbol;

use crate::compat;

use super::expr_kind::{
    BlockExpr, ExprKind, HoleExpr, InternalTypeExpr, MatchArmExpr, MatcherExpr, MotiveExpr,
    PiAdapterExpr, PiAppExpr, PiLambdaExpr, PiTypeExpr, StructCarrierExpr, ZenumCtorExpr,
    ZenumTypeExpr, ZfnAppExpr, ZfnTermExpr, ZstructDataExpr, ZstructTypeExpr,
};
use super::ids::{DeclZfnId, ZenumId, ZfnId, ZfnTarget, ZstructId};
use super::types::KernelDefs;

/// Raw `impl Dtt::Expr` entry indexed by `self_adt.did()` for Phase 1 decoding.
pub(super) type RawExprMap<'tcx> = HashMap<DefId, (DefId, Ty<'tcx>, Ty<'tcx>)>;

/// Resolve the owning domain module `DefId` of a `{Dom}::formation::AsType` struct.
fn domain_mod_of_as_type(tcx: TyCtxt<'_>, as_type_did: DefId) -> DefId {
    tcx.parent(tcx.parent(as_type_did))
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
    tcx.item_name(tcx.parent(hole_def_id))
}

/// Uniform decoder for one of the 17 `Dtt::ExprKind` constructors (pure `&` inputs).
pub(super) trait ExprDecode<'tcx>: Sized {
    /// The `Dtt::ExprKind::*` constructor `DefId` in [`KernelDefs`].
    fn kind_tag(kernel: &KernelDefs) -> DefId;

    /// Decode `Self` from `(def_id, self_ty, kind_args)` using immutable `classify_child`.
    fn decode(
        tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self>;
}

/// Typed projection of one `*Expr<'tcx>` payload out of [`ExprKind<'tcx>`].
pub(super) trait ExprView<'tcx>: Sized {
    /// Extract `&Self` when `kind` holds this variant.
    fn from_kind<'a>(kind: &'a ExprKind<'tcx>) -> Option<&'a Self>;
}

macro_rules! impl_expr_views {
    ($(($ty:ident, $variant:ident)),* $(,)?) => {
        $(
            impl<'tcx> ExprView<'tcx> for $ty<'tcx> {
                fn from_kind<'a>(kind: &'a ExprKind<'tcx>) -> Option<&'a Self> {
                    match kind {
                        ExprKind::$variant(inner) => Some(inner),
                        _ => None,
                    }
                }
            }
        )*
    };
}

impl_expr_views!(
    (ZenumTypeExpr, Zenum),
    (ZenumCtorExpr, ZenumCtor),
    (ZstructTypeExpr, Zstruct),
    (ZstructDataExpr, ZstructData),
    (PiTypeExpr, Pi),
    (PiLambdaExpr, PiLambda),
    (ZfnTermExpr, Zfn),
    (ZfnAppExpr, ZfnApp),
    (PiAppExpr, PiApp),
    (PiAdapterExpr, PiAdapter),
    (MotiveExpr, Motive),
    (MatcherExpr, Matcher),
    (MatchArmExpr, MatchArm),
    (StructCarrierExpr, StructCarrier),
    (BlockExpr, Block),
    (InternalTypeExpr, InternalType),
    (HoleExpr, Hole),
);

impl<'tcx> ExprDecode<'tcx> for ZenumTypeExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_zenum
    }
    fn decode(
        tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        _classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            mod_id: ZenumId(domain_mod_of_as_type(tcx, def_id)),
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for ZenumCtorExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_zenum_ctor
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[of_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            of: classify_child(of_ty)?.into_zenum()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for ZstructTypeExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_zstruct
    }
    fn decode(
        tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        _classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            mod_id: ZstructId(domain_mod_of_as_type(tcx, def_id)),
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for ZstructDataExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_zstruct_data
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[of_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            of: classify_child(of_ty)?.into_zstruct()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for PiTypeExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_pi
    }
    fn decode(
        tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        _classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            mod_id: DeclZfnId(domain_mod_of_as_type(tcx, def_id)),
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for PiLambdaExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_pi_lambda
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[of_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            of: classify_child(of_ty)?.into_pi()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for ZfnTermExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_zfn
    }
    fn decode(
        tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        _classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            target: zfn_target_of(tcx, def_id),
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for ZfnAppExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_zfn_app
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[fn_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            fn_term: classify_child(fn_ty)?.into_zfn_term()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for PiAppExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_pi_app
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[sig_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            sig: classify_child(sig_ty)?.into_pi()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for PiAdapterExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_pi_adapter
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[sig_ty, fn_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            sig: classify_child(sig_ty)?.into_pi()?,
            fn_term: classify_child(fn_ty)?.into_zfn_term()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for MotiveExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_motive
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[dom_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            dom: classify_child(dom_ty)?.into_domain()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for MatcherExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_matcher
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[dom_ty, motive_ty] = kind_args else { return None; };
        let dom = classify_child(dom_ty)?.into_domain()?;
        let motive = classify_child(motive_ty)?.into_motive()?;
        if dom.domain_id() != motive.dom.domain_id() || dom.def_id() != motive.dom.def_id() {
            return None;
        }
        Some(Self {
            ty: self_ty,
            def_id,
            motive,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for MatchArmExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_match_arm
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[dom_ty, motive_ty, matcher_ty] = kind_args else { return None; };
        let dom = classify_child(dom_ty)?.into_domain()?;
        let motive = classify_child(motive_ty)?.into_motive()?;
        let matcher = classify_child(matcher_ty)?.into_matcher()?;
        if dom.domain_id() != motive.dom.domain_id()
            || dom.domain_id() != matcher.motive.dom.domain_id()
            || motive.def_id != matcher.motive.def_id
        {
            return None;
        }
        Some(Self {
            ty: self_ty,
            def_id,
            matcher,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for StructCarrierExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_struct_carrier
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[of_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            of: classify_child(of_ty)?.into_zstruct()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for BlockExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_block
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[owner_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            owner: classify_child(owner_ty)?.into_zfn_term()?,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for InternalTypeExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_internal_type
    }
    fn decode(
        _tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        _classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
        })
    }
}

impl<'tcx> ExprDecode<'tcx> for HoleExpr<'tcx> {
    fn kind_tag(kernel: &KernelDefs) -> DefId {
        kernel.expr_kind_hole
    }
    fn decode(
        tcx: TyCtxt<'tcx>,
        def_id: DefId,
        self_ty: Ty<'tcx>,
        kind_args: &[Ty<'tcx>],
        classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
    ) -> Option<Self> {
        let &[owner_ty, enc_ty] = kind_args else { return None; };
        Some(Self {
            ty: self_ty,
            def_id,
            name: hole_name_of(tcx, def_id),
            owner: classify_child(owner_ty)?.into_zfn_term()?,
            enclosing: Box::new(classify_child(enc_ty)?.into_hole_enclosing()?),
        })
    }
}

/// Dispatch one `(self_ty, kind_ty)` pair to the matching [`ExprDecode`]
/// implementation (pure immutable inputs).
fn decode_tree<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    self_ty: Ty<'tcx>,
    kind_ty: Ty<'tcx>,
    classify_child: &impl Fn(Ty<'tcx>) -> Option<ExprKind<'tcx>>,
) -> Option<ExprKind<'tcx>> {
    let TyKind::Adt(self_adt, _) = self_ty.kind() else {
        return None;
    };
    let def_id = self_adt.did();
    let TyKind::Adt(kind_adt, kind_args) = kind_ty.kind() else {
        return None;
    };
    let kdid = kind_adt.did();
    let tys: Vec<Ty<'tcx>> = kind_args.types().collect();

    macro_rules! dispatch {
        ($(($ty:ident, $variant:ident)),* $(,)?) => {
            $(
                if kdid == <$ty<'tcx> as ExprDecode<'tcx>>::kind_tag(kernel) {
                    return <$ty<'tcx> as ExprDecode<'tcx>>::decode(
                        tcx, def_id, self_ty, &tys, classify_child,
                    )
                    .map(ExprKind::$variant);
                }
            )*
        };
    }

    dispatch!(
        (ZenumTypeExpr, Zenum),
        (ZenumCtorExpr, ZenumCtor),
        (ZstructTypeExpr, Zstruct),
        (ZstructDataExpr, ZstructData),
        (PiTypeExpr, Pi),
        (PiLambdaExpr, PiLambda),
        (ZfnTermExpr, Zfn),
        (ZfnAppExpr, ZfnApp),
        (PiAppExpr, PiApp),
        (PiAdapterExpr, PiAdapter),
        (MotiveExpr, Motive),
        (MatcherExpr, Matcher),
        (MatchArmExpr, MatchArm),
        (StructCarrierExpr, StructCarrier),
        (BlockExpr, Block),
        (InternalTypeExpr, InternalType),
        (HoleExpr, Hole),
    );
    None
}

/// Append `ty` to an immutable visited-`Ty` path (max depth <= 4).
fn push_visited<'tcx>(visited: &[Ty<'tcx>], ty: Ty<'tcx>) -> Vec<Ty<'tcx>> {
    let mut next = Vec::with_capacity(visited.len() + 1);
    next.extend_from_slice(visited);
    next.push(ty);
    next
}

/// Recursive Phase 1 decoder strictly reading from `raw_map` (zero solver fallback).
fn decode_raw_child<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    raw_map: &RawExprMap<'tcx>,
    ty: Ty<'tcx>,
    visited: &[Ty<'tcx>],
) -> Option<ExprKind<'tcx>> {
    if visited.contains(&ty) {
        return None;
    }
    let TyKind::Adt(adt, _) = ty.kind() else {
        return None;
    };
    let &(_, _, kind_ty) = raw_map.get(&adt.did())?;
    let next_visited = push_visited(visited, ty);
    decode_tree(tcx, kernel, ty, kind_ty, &|child_ty| {
        decode_raw_child(tcx, kernel, raw_map, child_ty, &next_visited)
    })
}

/// Phase 1 decode using the pre-scanned `raw_map` of all `impl Dtt::Expr`
/// items (strictly table-driven, zero trait-solver fallback).
pub(super) fn decode_raw_expr<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    raw_map: &RawExprMap<'tcx>,
    self_ty: Ty<'tcx>,
    kind_ty: Ty<'tcx>,
) -> Option<ExprKind<'tcx>> {
    let visited = [self_ty];
    decode_tree(tcx, kernel, self_ty, kind_ty, &|child_ty| {
        decode_raw_child(tcx, kernel, raw_map, child_ty, &visited)
    })
}

/// Recursive solver-driven classifier with an immutable visited-`Ty` cycle
/// guard for ad-hoc `Ty<'tcx>` queries outside Phase 1.
fn classify_via_solver<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    param_env: ty::ParamEnv<'tcx>,
    raw_ty: Ty<'tcx>,
    visited: &[Ty<'tcx>],
) -> Option<ExprKind<'tcx>> {
    let ty = if compat::as_projection(raw_ty).is_some() {
        compat::normalize_ty(tcx, param_env, raw_ty)
    } else {
        raw_ty
    };
    if visited.contains(&ty) {
        return None;
    }
    let next_visited = push_visited(visited, ty);
    let proj = compat::new_projection(tcx, kernel.expr_kind_assoc, ty);
    let norm_kind = compat::normalize_ty(tcx, param_env, proj);
    decode_tree(tcx, kernel, ty, norm_kind, &|child_ty| {
        classify_via_solver(tcx, kernel, param_env, child_ty, &next_visited)
    })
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
    classify_via_solver(tcx, kernel, param_env, ty, &[])
}
