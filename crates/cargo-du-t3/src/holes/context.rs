//! Translate `<zfn>::holes::<name>::Hole<Caps...>` generics and enclosing
//! impl predicates into deep-embedded [`HoleBinding`] entries.
//!
//! Because MLTT + NbE carrier structs (including `Hole<Caps...>`) are
//! unbounded on the struct declaration itself, parameter bounds live on the
//! enclosing `impl` (`_ReturnCheck`, `ArmCheck`, `Step_*__CanCall`,
//! `Block__CanCall` / `_Let_d`, or `Interface`). Remapping those clauses into
//! `Hole`'s generic parameter space gives exact surface bounds (including
//! index refinements and `let`-binding types), while filtering internal
//! `IH_*`, `_pi_motive`, and course-of-values `below` parameters keeps
//! `context` surface-accurate.

use std::collections::HashMap;

use rustc_middle::ty::{
    self, RegionExt, Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable,
};
use rustc_span::Symbol;

use crate::compat;
use crate::program::{DomainId, ExprKind, Program, ZfnBody, ZfnId};

use super::site::{ResolvedSite, clause_mentions_adt, find_hole_ty_in, find_hole_ty_in_clauses};
use super::{HoleBinding, HoleInfo, lattice};

/// Identify the internal course-of-values parameter symbol on a `SmallBelow` /
/// `LargeBelow` function (the trailing type parameter of its top-level `Arm*`
/// struct, which is also captured into nested matches, blocks, and struct
/// literals inside that function).
fn internal_below_param_name(
    tcx: TyCtxt<'_>,
    prog: &Program<'_>,
    hole: &HoleInfo<'_>,
) -> Option<Symbol> {
    let zfn = prog.zfns.get(&hole.owner_fn)?;
    let ZfnBody::Match { match_id, .. } = zfn.body else {
        return None;
    };
    let m = prog.matches.get(&match_id)?;
    if !m.kind.is_below() {
        return None;
    }
    let arm_struct = m.arms.iter().find_map(|a| a.arm_struct)?;
    tcx.generics_of(arm_struct)
        .own_params
        .iter()
        .rev()
        .find(|p| matches!(p.kind, ty::GenericParamDefKind::Type { .. }))
        .map(|p| p.name)
}

/// Folder remapping `resolved.impl_did`'s generic parameters (and optional
/// `let`-binding projections) into `hole_struct`'s parameter space.
struct ImplToHoleFolder<'tcx> {
    tcx: TyCtxt<'tcx>,
    ty_map: HashMap<u32, Ty<'tcx>>,
    region_map: HashMap<u32, ty::Region<'tcx>>,
    proj_map: Vec<(Ty<'tcx>, Ty<'tcx>)>,
    unmapped: bool,
}

impl<'tcx> TypeFolder<TyCtxt<'tcx>> for ImplToHoleFolder<'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn fold_ty(&mut self, t: Ty<'tcx>) -> Ty<'tcx> {
        for &(from, to) in &self.proj_map {
            if t == from {
                return to;
            }
        }
        if let TyKind::Param(p) = t.kind() {
            if let Some(&mapped) = self.ty_map.get(&p.index) {
                return mapped;
            }
            self.unmapped = true;
            return t;
        }
        t.super_fold_with(self)
    }

    fn fold_region(&mut self, r: ty::Region<'tcx>) -> ty::Region<'tcx> {
        if let ty::RegionKind::ReEarlyParam(ep) = r.kind() {
            if let Some(&mapped) = self.region_map.get(&ep.index) {
                return mapped;
            }
            self.unmapped = true;
        }
        r
    }
}

/// Gather remapped ambient predicates in `hole_struct`'s generic parameter
/// space from both `hole_struct` itself and the resolved enclosing `impl`.
fn collect_hole_preds<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleInfo<'tcx>,
    resolved: Option<&ResolvedSite<'tcx>>,
) -> Vec<ty::Clause<'tcx>> {
    let hole_struct = hole.hole_struct;
    let mut preds: Vec<ty::Clause<'tcx>> = compat::explicit_predicates_of(tcx, hole_struct)
        .into_iter()
        .map(|(c, _)| c)
        .collect();

    let Some(res) = resolved else {
        return preds;
    };

    let hole_gens = tcx.generics_of(hole_struct);
    let impl_gens = tcx.generics_of(res.impl_did);

    let mut ty_map: HashMap<u32, Ty<'tcx>> = HashMap::new();
    let mut region_map: HashMap<u32, ty::Region<'tcx>> = HashMap::new();
    let mut proj_map: Vec<(Ty<'tcx>, Ty<'tcx>)> = Vec::new();
    let mut let_proj_assocs: Vec<(rustc_hir::def_id::DefId, ty::GenericArgsRef<'tcx>, Ty<'tcx>)> =
        Vec::new();

    if let Some(hole_ty) = find_hole_ty_in(res.enclosing_expr, hole_struct)
        .or_else(|| find_hole_ty_in_clauses(&res.extra_where, hole_struct))
    {
        if let TyKind::Adt(_, hole_args) = hole_ty.kind() {
            for (hparam, arg) in hole_gens.own_params.iter().zip(hole_args.iter()) {
                match hparam.kind {
                    ty::GenericParamDefKind::Type { .. } => {
                        let hty = Ty::new_param(tcx, hparam.index, hparam.name);
                        let Some(arg_ty) = arg.as_type() else {
                            continue;
                        };
                        let unwrapped = match compat::as_projection(arg_ty) {
                            Some((nf, inner)) if nf == prog.kernel.nf_assoc => inner,
                            _ => arg_ty,
                        };
                        if let TyKind::Param(p) = unwrapped.kind() {
                            ty_map.entry(p.index).or_insert(hty);
                        } else if let TyKind::Alias(_, alias) = unwrapped.kind() {
                            if let ty::AliasTyKind::Projection { def_id: assoc_did } = alias.kind {
                                proj_map.push((unwrapped, hty));
                                if arg_ty != unwrapped {
                                    proj_map.push((arg_ty, hty));
                                }
                                let_proj_assocs.push((assoc_did, alias.args, hty));
                            }
                        }
                    }
                    ty::GenericParamDefKind::Lifetime => {
                        let Some(arg_r) = arg.as_region() else {
                            continue;
                        };
                        if let ty::RegionKind::ReEarlyParam(ep) = arg_r.kind() {
                            let hr = ty::Region::new_early_param(
                                tcx,
                                ty::EarlyParamRegion {
                                    index: hparam.index,
                                    name: hparam.name,
                                },
                            );
                            region_map.entry(ep.index).or_insert(hr);
                        }
                    }
                    ty::GenericParamDefKind::Const { .. } => {}
                }
            }
        }
    }

    for iparam in &impl_gens.own_params {
        match iparam.kind {
            ty::GenericParamDefKind::Type { .. } => {
                if !ty_map.contains_key(&iparam.index) {
                    if let Some(hparam) = hole_gens.own_params.iter().find(|hp| {
                        matches!(hp.kind, ty::GenericParamDefKind::Type { .. })
                            && hp.name == iparam.name
                    }) {
                        ty_map.insert(
                            iparam.index,
                            Ty::new_param(tcx, hparam.index, hparam.name),
                        );
                    }
                }
            }
            ty::GenericParamDefKind::Lifetime => {
                if !region_map.contains_key(&iparam.index) {
                    if let Some(hparam) = hole_gens.own_params.iter().find(|hp| {
                        matches!(hp.kind, ty::GenericParamDefKind::Lifetime)
                            && hp.name == iparam.name
                    }) {
                        region_map.insert(
                            iparam.index,
                            ty::Region::new_early_param(
                                tcx,
                                ty::EarlyParamRegion {
                                    index: hparam.index,
                                    name: hparam.name,
                                },
                            ),
                        );
                    }
                }
            }
            ty::GenericParamDefKind::Const { .. } => {}
        }
    }

    let remap_clause = |c: ty::Clause<'tcx>| -> Option<ty::Clause<'tcx>> {
        let mut folder = ImplToHoleFolder {
            tcx,
            ty_map: ty_map.clone(),
            region_map: region_map.clone(),
            proj_map: proj_map.clone(),
            unmapped: false,
        };
        let folded = c.fold_with(&mut folder);
        (!folder.unmapped).then_some(folded)
    };

    for (c, _) in compat::explicit_predicates_of(tcx, res.impl_did) {
        if clause_mentions_adt(c, hole_struct) {
            continue;
        }
        if let Some(folded) = remap_clause(c) {
            if !preds.contains(&folded) {
                preds.push(folded);
            }
        }
    }

    for (assoc_did, alias_args, _hty) in let_proj_assocs {
        for inst in compat::item_bounds(tcx, assoc_did, alias_args) {
            if clause_mentions_adt(inst, hole_struct) {
                continue;
            }
            if let Some(folded) = remap_clause(inst) {
                if !preds.contains(&folded) {
                    preds.push(folded);
                }
            }
        }
    }

    preds
}

/// Extract ordered local [`HoleBinding`] entries and remapped `hole_struct`
/// ambient predicates from `hole` and its resolved enclosing site.
pub(crate) fn extract_context<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleInfo<'tcx>,
    resolved: Option<&ResolvedSite<'tcx>>,
) -> (Vec<HoleBinding<'tcx>>, Vec<ty::Clause<'tcx>>) {
    let hole_struct = hole.hole_struct;
    let below_param = internal_below_param_name(tcx, prog, hole);
    let gens = tcx.generics_of(hole_struct);
    let preds = collect_hole_preds(tcx, prog, hole, resolved);
    let env = compat::elaborated_param_env(tcx, preds.iter().copied());
    let mut entries = Vec::with_capacity(gens.own_params.len());

    for param in &gens.own_params {
        match param.kind {
            ty::GenericParamDefKind::Lifetime => {
                let mut outlives = Vec::new();
                for clause in &preds {
                    if let ty::ClauseKind::RegionOutlives(ro) = clause.kind().skip_binder() {
                        let matches_param = match ro.0.kind() {
                            ty::RegionKind::ReEarlyParam(ep) => ep.index == param.index,
                            _ => false,
                        };
                        if matches_param && !outlives.contains(&ro.1) {
                            outlives.push(ro.1);
                        }
                    }
                }
                entries.push(HoleBinding::Lifetime {
                    param_index: param.index,
                    name: param.name,
                    outlives,
                });
            }
            ty::GenericParamDefKind::Type { .. } => {
                if below_param == Some(param.name) {
                    continue;
                }
                let target_ty = Ty::new_param(tcx, param.index, param.name);
                if is_internal_ih_binding(tcx, prog, hole.owner_fn, target_ty, &preds) {
                    continue;
                }
                let bounds =
                    lattice::extract_direct_from_clauses(tcx, prog, env, target_ty, &preds);
                entries.push(HoleBinding::Type {
                    param_index: param.index,
                    name: param.name,
                    ty: target_ty,
                    bounds,
                });
            }
            ty::GenericParamDefKind::Const { .. } => {
                let ty = compat::type_of(tcx, param.def_id);
                entries.push(HoleBinding::Const {
                    param_index: param.index,
                    name: param.name,
                    ty,
                });
            }
        }
    }
    (entries, preds)
}

/// Whether a captured type parameter is an internal match induction-hypothesis
/// carrier (bounded solely by `OfType<MatchAsType>`, `OfType<TypeSort>`,
/// `LargeInfer<SortBump>`, `BelowPairType`, or an internal `_pi_motive` Pi
/// domain owned by `owner_fn`).
fn is_internal_ih_binding<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    owner_fn: ZfnId,
    target_ty: Ty<'tcx>,
    preds: &[ty::Clause<'tcx>],
) -> bool {
    let is_internal_target = |arg_ty: Ty<'tcx>| {
        if let TyKind::Adt(adt, _) = arg_ty.kind() {
            matches!(
                prog.exprs.get(&adt.did()).map(|e| &e.kind),
                Some(
                    ExprKind::MatchAsType(_)
                        | ExprKind::TypeSort(_)
                        | ExprKind::SortBump(_)
                        | ExprKind::BelowPairType(_)
                )
            )
        } else {
            false
        }
    };
    let mut saw_internal = false;
    for clause in preds {
        if let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
            if tp.def_id() == prog.kernel.is_def_eq {
                if let Some((proj_did, proj_self)) = compat::as_projection(tp.self_ty()) {
                    if proj_did == prog.kernel.infer_type_assoc && proj_self == target_ty {
                        if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                            if is_internal_target(arg_ty) {
                                saw_internal = true;
                                continue;
                            }
                        }
                        return false;
                    }
                }
            }
            if tp.self_ty() != target_ty {
                continue;
            }
            if prog.large_infer_to_domain.contains_key(&tp.def_id()) {
                saw_internal = true;
                continue;
            }
            if let Some(DomainId::DeclZfn(did)) = prog.domain_judgement_to_domain(tp.def_id()) {
                if tcx.opt_parent(did.0) == Some(owner_fn.0) {
                    saw_internal = true;
                    continue;
                }
            }
            if lattice::is_internal_supertrait(tcx, prog, tp.def_id()) {
                continue;
            }
            if tp.def_id() == prog.kernel.of_type {
                if let Some(arg_ty) = tp.trait_ref.args.types().nth(1) {
                    if is_internal_target(arg_ty) {
                        saw_internal = true;
                        continue;
                    }
                }
            }
            return false;
        }
    }
    saw_internal
}
