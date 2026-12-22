//! O(1) hole site resolution directly from `HoleExpr::enclosing`
//! (`IsHoleEnclosingKind`).

use std::collections::HashMap;

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable};
use rustc_span::Symbol;

use crate::compat;
use crate::program::{
    BlockId, ExprKind, HoleEnclosingExpr, MatchId, MatchOwner, MatchScrut, Program, StructLitId,
    ZfnBody,
};

use super::{HoleInfo, HoleSite};

/// Resolved enclosing site plus all raw inputs needed for backwards inference.
pub(super) struct ResolvedSite<'tcx> {
    pub site: HoleSite<'tcx>,
    pub enclosing_expr: Ty<'tcx>,
    pub impl_did: DefId,
    pub root_clauses: Vec<ty::Clause<'tcx>>,
    pub extra_where: Vec<ty::Clause<'tcx>>,
    /// Whether `impl_did`'s own `where`-clauses belong solely to this single
    /// expression (true for `ZfnBody`, `MatchArm`, `MatchScrutinee`; false for
    /// multi-item `ComputeBlock` and `Interface` impls where `walk_super_exprs`
    /// already extracts the item's own obligations without bleeding across
    /// sibling `let` bindings or fields).
    pub include_impl_where: bool,
}

/// Unwrap `<X as HasEval>::__NF` and `__LocalEval<...>` wrappers around a
/// `HasEval::__NF` RHS so the hole's surface enclosing expression is exposed.
fn unwrap_nf_rhs<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, mut ty: Ty<'tcx>) -> Ty<'tcx> {
    for _ in 0..4 {
        match ty.kind() {
            TyKind::Alias(_, alias) => match alias.kind {
                ty::AliasTyKind::Projection { def_id } if def_id == prog.kernel.nf_assoc => {
                    ty = alias.self_ty();
                }
                ty::AliasTyKind::Free { def_id } if prog.step_alias_to_zfn.contains_key(&def_id) => {
                    ty = tcx
                        .type_of(def_id)
                        .instantiate(tcx, alias.args)
                        .skip_normalization();
                }
                _ => break,
            },
            _ => break,
        }
    }
    ty
}

/// Resolve the hole's exact site in O(1) directly from `hole.enclosing`.
pub(super) fn resolve_site<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleInfo<'tcx>,
) -> Option<ResolvedSite<'tcx>> {
    let hole_struct = hole.hole_struct;
    match &hole.enclosing {
        HoleEnclosingExpr::ZfnApp(_) => {
            let zfn = prog.zfns.get(&hole.owner_fn)?;
            let ZfnBody::Direct {
                eval_impl,
                return_check_impl,
            } = zfn.body
            else {
                return None;
            };
            let impl_local = return_check_impl.or(eval_impl)?;
            let impl_did = impl_local.to_def_id();
            let (rhs_ty, root_clauses) = if let Some(rc) = return_check_impl {
                let rc_did = rc.to_def_id();
                let tr = compat::impl_trait_ref(tcx, rc_did);
                let ret_assoc = compat::assoc_items(tcx, tr.def_id)
                    .into_iter()
                    .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                    .last()
                    .map(|(_, d, _)| d)?;
                let (_, rhs_ty, _) = compat::impl_assoc_type_by_def(tcx, rc_did, ret_assoc)?;
                let clauses = assoc_item_clauses_for_rhs(tcx, tr, rc_did, ret_assoc, rhs_ty);
                (rhs_ty, clauses)
            } else {
                let (_, raw_ty, _) =
                    compat::impl_assoc_type_by_def(tcx, impl_did, prog.kernel.nf_assoc)?;
                (unwrap_nf_rhs(tcx, prog, raw_ty), Vec::new())
            };
            let mut extra_where = Vec::new();
            if let Some(ev) = eval_impl {
                if ev != impl_local {
                    extra_where.extend(
                        compat::explicit_predicates_of(tcx, ev.to_def_id())
                            .into_iter()
                            .map(|(c, _)| c),
                    );
                }
            }
            let site = detect_struct_targ_site(prog, rhs_ty, hole_struct).unwrap_or(
                HoleSite::ZfnBody {
                    impl_def_id: impl_local,
                    enclosing_expr: rhs_ty,
                },
            );
            Some(ResolvedSite {
                site,
                enclosing_expr: rhs_ty,
                impl_did,
                root_clauses,
                extra_where,
                include_impl_where: true,
            })
        }
        HoleEnclosingExpr::MatchArm(arm_expr) => {
            let mid = MatchId(tcx.parent(arm_expr.def_id));
            let m = prog.matches.get(&mid)?;
            let (arm_index, arm) = m
                .arms
                .iter()
                .enumerate()
                .find(|(_, a)| a.arm_struct == Some(arm_expr.def_id))?;
            let impl_local = arm.arm_check_impl.or(arm.eval_impl)?;
            let impl_did = impl_local.to_def_id();
            let (rhs_ty, root_clauses) = if let Some(ac) = arm.arm_check_impl {
                let ac_did = ac.to_def_id();
                let tr = compat::impl_trait_ref(tcx, ac_did);
                let res_assoc = compat::assoc_items(tcx, tr.def_id)
                    .into_iter()
                    .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                    .last()
                    .map(|(_, d, _)| d)?;
                let (_, rhs_ty, _) = compat::impl_assoc_type_by_def(tcx, ac_did, res_assoc)?;
                let clauses = assoc_item_clauses_for_rhs(tcx, tr, ac_did, res_assoc, rhs_ty);
                (rhs_ty, clauses)
            } else {
                let (_, raw_ty, _) =
                    compat::impl_assoc_type_by_def(tcx, impl_did, prog.kernel.nf_assoc)?;
                (unwrap_nf_rhs(tcx, prog, raw_ty), Vec::new())
            };
            let mut extra_where = Vec::new();
            if let Some(ev) = arm.eval_impl {
                if ev != impl_local {
                    extra_where.extend(
                        compat::explicit_predicates_of(tcx, ev.to_def_id())
                            .into_iter()
                            .map(|(c, _)| c),
                    );
                }
            }
            let site = detect_struct_targ_site(prog, rhs_ty, hole_struct).unwrap_or(
                HoleSite::MatchArm {
                    match_id: mid,
                    arm_index,
                    impl_def_id: impl_local,
                    enclosing_expr: rhs_ty,
                },
            );
            Some(ResolvedSite {
                site,
                enclosing_expr: rhs_ty,
                impl_did,
                root_clauses,
                extra_where,
                include_impl_where: true,
            })
        }
        HoleEnclosingExpr::PiMotiveStep(step_expr) => {
            let mid = MatchId(tcx.parent(step_expr.def_id));
            let local_mod = mid.0.as_local()?;
            let mut step_cc_trait: Option<DefId> = None;
            for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                if !tcx.impl_is_of_trait(impl_local) {
                    continue;
                }
                let tr = compat::impl_trait_ref(tcx, impl_local.to_def_id());
                if tr.def_id != prog.kernel.has_eval_trait {
                    continue;
                }
                if !matches!(tr.self_ty().kind(), TyKind::Adt(adt, _) if adt.did() == step_expr.def_id)
                {
                    continue;
                }
                for (clause, _) in compat::explicit_predicates_of(tcx, impl_local.to_def_id()) {
                    if let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
                        if matches!(tp.self_ty().kind(), TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator)
                            && tcx.opt_parent(tp.def_id()) == Some(mid.0)
                        {
                            step_cc_trait = Some(tp.def_id());
                            break;
                        }
                    }
                }
                if step_cc_trait.is_some() {
                    break;
                }
            }
            let target_cc = step_cc_trait?;
            for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                if !tcx.impl_is_of_trait(impl_local) {
                    continue;
                }
                let impl_did = impl_local.to_def_id();
                let tr = compat::impl_trait_ref(tcx, impl_did);
                if matches!(tr.self_ty().kind(), TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator)
                    && tr.def_id == target_cc
                {
                    let out_assoc = compat::assoc_items(tcx, tr.def_id)
                        .into_iter()
                        .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                        .last()
                        .map(|(_, d, _)| d)?;
                    let (_, raw_rhs, _) = compat::impl_assoc_type_by_def(tcx, impl_did, out_assoc)?;
                    let clauses = assoc_item_clauses_for_rhs(tcx, tr, impl_did, out_assoc, raw_rhs);
                    let rhs_ty = unwrap_nf_rhs(tcx, prog, raw_rhs);
                    let site = detect_struct_targ_site(prog, rhs_ty, hole_struct).unwrap_or(
                        HoleSite::MatchArm {
                            match_id: mid,
                            arm_index: 0,
                            impl_def_id: impl_local,
                            enclosing_expr: rhs_ty,
                        },
                    );
                    return Some(ResolvedSite {
                        site,
                        enclosing_expr: rhs_ty,
                        impl_did,
                        root_clauses: clauses,
                        extra_where: Vec::new(),
                        include_impl_where: true,
                    });
                }
            }
            None
        }
        HoleEnclosingExpr::Matcher(matcher_expr) => {
            let mid = MatchId(tcx.parent(matcher_expr.def_id));
            let m = prog.matches.get(&mid)?;
            let MatchScrut::Expr {
                scrut_ty: Some(scrut_ty),
                ..
            } = m.scrut
            else {
                return None;
            };
            let parent_impl = find_match_parent_impl(tcx, prog, mid, m.owner, hole_struct)?;
            let root_clauses = scrutinee_expected_clauses(tcx, m.input_trait, parent_impl, scrut_ty);
            Some(ResolvedSite {
                site: HoleSite::MatchScrutinee {
                    match_id: mid,
                    enclosing_expr: scrut_ty,
                },
                enclosing_expr: scrut_ty,
                impl_did: parent_impl.to_def_id(),
                root_clauses,
                extra_where: Vec::new(),
                include_impl_where: true,
            })
        }
        HoleEnclosingExpr::BRecStepImpl(step_expr) => {
            let mid = MatchId(tcx.parent(step_expr.def_id));
            let m = prog.matches.get(&mid)?;
            let MatchScrut::Expr {
                scrut_ty: Some(scrut_ty),
                ..
            } = m.scrut
            else {
                return None;
            };
            let parent_impl = find_match_parent_impl(tcx, prog, mid, m.owner, hole_struct)?;
            let root_clauses = scrutinee_expected_clauses(tcx, m.input_trait, parent_impl, scrut_ty);
            Some(ResolvedSite {
                site: HoleSite::MatchScrutinee {
                    match_id: mid,
                    enclosing_expr: scrut_ty,
                },
                enclosing_expr: scrut_ty,
                impl_did: parent_impl.to_def_id(),
                root_clauses,
                extra_where: Vec::new(),
                include_impl_where: true,
            })
        }
        HoleEnclosingExpr::Block(block_expr) => {
            let bid = BlockId(tcx.parent(block_expr.def_id));
            let blk = prog.blocks.get(&bid)?;
            let local_mod = bid.0.as_local()?;

            let mut block_impls: Vec<(LocalDefId, DefId)> = Vec::new();
            for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                if !tcx.impl_is_of_trait(impl_local) {
                    continue;
                }
                let tr = compat::impl_trait_ref(tcx, impl_local.to_def_id());
                if tcx.opt_parent(tr.def_id) == Some(bid.0) {
                    block_impls.push((impl_local, tr.def_id));
                }
            }

            for &let_name in &blk.let_names {
                for &(impl_local, trait_did) in &block_impls {
                    let Some((_, assoc_did, _)) = compat::assoc_items(tcx, trait_did)
                        .into_iter()
                        .find(|(n, _, _)| *n == let_name)
                    else {
                        continue;
                    };
                    let impl_did = impl_local.to_def_id();
                    if let Some((_, rhs_ty, _)) =
                        compat::impl_assoc_type_by_def(tcx, impl_did, assoc_did)
                    {
                        if ty_mentions_adt(rhs_ty, hole_struct) {
                            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
                            let root_clauses = assoc_item_clauses_for_rhs(
                                tcx, impl_tr, impl_did, assoc_did, rhs_ty,
                            );
                            let site = detect_struct_targ_site(prog, rhs_ty, hole_struct)
                                .unwrap_or(HoleSite::LetRhs {
                                    block_id: bid,
                                    let_name,
                                    impl_def_id: impl_local,
                                    enclosing_expr: rhs_ty,
                                });
                            return Some(ResolvedSite {
                                site,
                                enclosing_expr: rhs_ty,
                                impl_did,
                                root_clauses,
                                extra_where: Vec::new(),
                                include_impl_where: false,
                            });
                        }
                    }
                }
            }

            let impl_local = blk.impl_def_id;
            let impl_did = impl_local.to_def_id();
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let (_, rhs_ty, _) =
                compat::impl_assoc_type_by_def(tcx, impl_did, blk.return_assoc)?;
            let root_clauses =
                assoc_item_clauses_for_rhs(tcx, impl_tr, impl_did, blk.return_assoc, rhs_ty);
            let site = detect_struct_targ_site(prog, rhs_ty, hole_struct).unwrap_or(
                HoleSite::BlockTail {
                    block_id: bid,
                    impl_def_id: impl_local,
                    enclosing_expr: rhs_ty,
                },
            );
            Some(ResolvedSite {
                site,
                enclosing_expr: rhs_ty,
                impl_did,
                root_clauses,
                extra_where: Vec::new(),
                include_impl_where: false,
            })
        }
        /// A hole directly enclosed by a nested `_match_k::Match` carrier *is*
        /// the match expression itself: the carrier exposes no finer structural
        /// sub-site (its arms report `MatchArm`, its scrutinee reports
        /// `Matcher` / `BRecStepImpl`), so the site stays unresolved while
        /// `context`, `goal`, and suggestions still derive from the hole's own
        /// generics via `DefId` reflection on `hole.owner_fn`.
        HoleEnclosingExpr::Match(_) => None,
        HoleEnclosingExpr::StructCarrier(sc_expr) => {
            let sid = StructLitId(tcx.parent(sc_expr.def_id));
            let sl = prog.struct_lits.get(&sid)?;
            let zs = prog.zstructs.get(&sl.target_dom)?;
            let impl_local = sl.impl_def_id;
            let impl_did = impl_local.to_def_id();

            for item in &zs.items {
                if !matches!(item.kind, ty::AssocKind::Type { .. })
                    || !tcx.generics_of(item.def_id).own_params.is_empty()
                {
                    continue;
                }
                if let Some((_, rhs_ty, _)) =
                    compat::impl_assoc_type_by_def(tcx, impl_did, item.def_id)
                {
                    if ty_mentions_adt(rhs_ty, hole_struct) {
                        let (bound_tr, bound_assoc) = compat::assoc_items(tcx, zs.canonical_trait)
                            .into_iter()
                            .find(|(n, _, k)| {
                                *n == item.name && matches!(k, ty::AssocKind::Type { .. })
                            })
                            .map(|(_, did, _)| {
                                (
                                    ty::TraitRef::new_from_args(
                                        tcx,
                                        zs.canonical_trait,
                                        sl.iface_trait_ref.args,
                                    ),
                                    did,
                                )
                            })
                            .unwrap_or((sl.iface_trait_ref, item.def_id));
                        let root_clauses = assoc_item_clauses_for_rhs(
                            tcx,
                            bound_tr,
                            impl_did,
                            bound_assoc,
                            rhs_ty,
                        );
                        let site = detect_struct_targ_site(prog, rhs_ty, hole_struct).unwrap_or(
                            HoleSite::StructField {
                                struct_lit_id: sid,
                                field_name: item.name,
                                impl_def_id: impl_local,
                                enclosing_expr: rhs_ty,
                            },
                        );
                        return Some(ResolvedSite {
                            site,
                            enclosing_expr: rhs_ty,
                            impl_did,
                            root_clauses,
                            extra_where: Vec::new(),
                            include_impl_where: false,
                        });
                    }
                }
            }
            None
        }
    }
}

/// Detect whether `rhs_ty` is a struct-literal `Dom::Data<..., Hole, ..., _struct_k::Carrier<...>>`
/// whose generic type argument slot contains `hole_struct`.
fn detect_struct_targ_site<'tcx>(
    prog: &Program<'tcx>,
    rhs_ty: Ty<'tcx>,
    hole_struct: DefId,
) -> Option<HoleSite<'tcx>> {
    let TyKind::Adt(adt, args) = rhs_ty.kind() else {
        return None;
    };
    if !matches!(
        prog.exprs.get(&adt.did()).map(|e| &e.kind),
        Some(ExprKind::ZstructData(_))
    ) {
        return None;
    }
    let types: Vec<Ty<'tcx>> = args.types().collect();
    let carrier_ty = *types.last()?;
    let TyKind::Adt(carrier_adt, _) = carrier_ty.kind() else {
        return None;
    };
    let carrier_entry = prog.exprs.get(&carrier_adt.did())?;
    let ExprKind::StructCarrier(_) = carrier_entry.kind else {
        return None;
    };
    let sid = StructLitId(carrier_entry.mod_id);
    if !prog.struct_lits.contains_key(&sid) {
        return None;
    }
    for (idx, &targ) in types[..types.len() - 1].iter().enumerate() {
        if ty_mentions_adt(targ, hole_struct) {
            return Some(HoleSite::StructTypeArg {
                struct_lit_id: sid,
                arg_index: idx,
                enclosing_expr: rhs_ty,
            });
        }
    }
    None
}

/// Find the parent `impl` `LocalDefId` whose `where`-clauses dispatch into
/// expression-scrutinee match `mid`.
fn find_match_parent_impl<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    mid: MatchId,
    owner: MatchOwner,
    hole_struct: DefId,
) -> Option<LocalDefId> {
    let mut candidates: Vec<LocalDefId> = Vec::new();
    match owner {
        MatchOwner::Zfn(zid) => {
            if let Some(zfn) = prog.zfns.get(&zid) {
                match zfn.body {
                    ZfnBody::Direct {
                        eval_impl,
                        return_check_impl,
                    } => {
                        if let Some(im) = eval_impl {
                            candidates.push(im);
                        }
                        if let Some(im) = return_check_impl {
                            candidates.push(im);
                        }
                    }
                    ZfnBody::Match { eval_impl, .. } => {
                        if let Some(im) = eval_impl {
                            candidates.push(im);
                        }
                    }
                }
            }
            if let Some(local_mod) = zid.0.as_local() {
                for im in compat::local_impls_in_mod(tcx, local_mod) {
                    if tcx.impl_is_of_trait(im) && !candidates.contains(&im) {
                        candidates.push(im);
                    }
                }
            }
        }
        MatchOwner::Match(parent_mid) => {
            if let Some(pm) = prog.matches.get(&parent_mid) {
                for arm in &pm.arms {
                    if let Some(im) = arm.eval_impl {
                        candidates.push(im);
                    }
                    if let Some(im) = arm.arm_check_impl {
                        candidates.push(im);
                    }
                }
            }
            if let Some(local_mod) = parent_mid.0.as_local() {
                for im in compat::local_impls_in_mod(tcx, local_mod) {
                    if tcx.impl_is_of_trait(im) && !candidates.contains(&im) {
                        candidates.push(im);
                    }
                }
            }
        }
        MatchOwner::Block(bid) => {
            if let Some(blk) = prog.blocks.get(&bid) {
                candidates.push(blk.impl_def_id);
            }
            if let Some(local_mod) = bid.0.as_local() {
                for im in compat::local_impls_in_mod(tcx, local_mod) {
                    if tcx.impl_is_of_trait(im) && !candidates.contains(&im) {
                        candidates.push(im);
                    }
                }
            }
        }
        MatchOwner::StructLit(sid) => {
            if let Some(sl) = prog.struct_lits.get(&sid) {
                candidates.push(sl.impl_def_id);
            }
        }
    }
    for im in &candidates {
        for (c, _) in compat::explicit_predicates_of(tcx, im.to_def_id()) {
            if clause_mentions_adt(c, hole_struct) {
                if let ty::ClauseKind::Trait(tp) = c.kind().skip_binder() {
                    if tcx.opt_parent(tp.def_id()) == Some(mid.0) {
                        return Some(*im);
                    }
                    let target_ty = unwrap_nf_rhs(tcx, prog, tp.self_ty());
                    if let Some((assoc_did, _)) = compat::as_projection(target_ty) {
                        if prog.elim_assoc_to_domain.contains_key(&assoc_did) {
                            if let TyKind::Alias(_, alias) = target_ty.kind() {
                                if alias.args.types().any(|t| {
                                    let inner = match t.kind() {
                                        TyKind::Adt(a, a_args)
                                            if prog.brec_matcher_to_zenum.contains_key(&a.did()) =>
                                        {
                                            a_args.types().next().unwrap_or(t)
                                        }
                                        _ => t,
                                    };
                                    matches!(
                                        inner.kind(),
                                        TyKind::Adt(a, _)
                                            if prog.matcher_struct_to_match.get(&a.did()) == Some(&mid)
                                    )
                                }) {
                                    return Some(*im);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Extract expected bounds for an expression-scrutinee match from
/// `_match_k::Input::__Scrut`'s item bounds, substituting `<Self as Input>::__Scrut`
/// to `scrut_ty` and any `<Self as Input>::Param` to the parent impl's matching parameter.
fn scrutinee_expected_clauses<'tcx>(
    tcx: TyCtxt<'tcx>,
    input_trait: Option<DefId>,
    parent_impl: LocalDefId,
    scrut_ty: Ty<'tcx>,
) -> Vec<ty::Clause<'tcx>> {
    let Some(input_tr) = input_trait else {
        return Vec::new();
    };
    let Some((_, scrut_assoc, _)) = compat::assoc_items(tcx, input_tr)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "__Scrut")
    else {
        return Vec::new();
    };
    let id_args = ty::GenericArgs::identity_for_item(tcx, input_tr);
    let raw_bounds = compat::item_bounds(tcx, scrut_assoc, id_args);
    let proj_ty = Ty::new_projection_from_args(tcx, ty::IsRigid::No, scrut_assoc, id_args);

    let parent_gens = tcx.generics_of(parent_impl.to_def_id());
    let mut param_map = HashMap::new();
    for p in &parent_gens.own_params {
        if matches!(p.kind, ty::GenericParamDefKind::Type { .. }) {
            param_map.insert(p.name, Ty::new_param(tcx, p.index, p.name));
        }
    }
    let mut folder = ScrutBoundFolder {
        tcx,
        input_tr,
        proj_ty,
        scrut_ty,
        param_map,
    };
    raw_bounds
        .into_iter()
        .map(|c| c.fold_with(&mut folder))
        .collect()
}

/// Folder rewriting `<Self as Input>::__Scrut ↦ scrut_ty` and
/// `<Self as Input>::Param ↦ parent_param`.
struct ScrutBoundFolder<'tcx> {
    tcx: TyCtxt<'tcx>,
    input_tr: DefId,
    proj_ty: Ty<'tcx>,
    scrut_ty: Ty<'tcx>,
    param_map: HashMap<Symbol, Ty<'tcx>>,
}

impl<'tcx> TypeFolder<TyCtxt<'tcx>> for ScrutBoundFolder<'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn fold_ty(&mut self, ty: Ty<'tcx>) -> Ty<'tcx> {
        if ty == self.proj_ty {
            return self.scrut_ty;
        }
        if let Some((assoc_did, _)) = compat::as_projection(ty) {
            if self.tcx.parent(assoc_did) == self.input_tr {
                let name = self.tcx.item_name(assoc_did);
                if let Some(&mapped) = self.param_map.get(&name) {
                    return mapped;
                }
            }
        }
        ty.super_fold_with(self)
    }
}

/// Instantiate `item_bounds` of associated type `assoc_did` on `trait_ref`,
/// substituting `<Self as Trait>::Assoc` with `rhs_ty` AND substituting any
/// sibling associated-type projections (such as `ArmCheck::__RetIdx_*`) from
/// `impl_did`.
fn assoc_item_clauses_for_rhs<'tcx>(
    tcx: TyCtxt<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
    impl_did: DefId,
    assoc_did: DefId,
    rhs_ty: Ty<'tcx>,
) -> Vec<ty::Clause<'tcx>> {
    let mut repl = HashMap::new();
    let proj_ty = Ty::new_projection_from_args(tcx, ty::IsRigid::No, assoc_did, trait_ref.args);
    repl.insert(proj_ty, rhs_ty);

    for item in tcx.associated_items(impl_did).in_definition_order() {
        if !matches!(item.kind, ty::AssocKind::Type { .. }) {
            continue;
        }
        let Some(tr_item_did) = item.trait_item_def_id() else {
            continue;
        };
        if tr_item_did == assoc_did || !tcx.generics_of(tr_item_did).own_params.is_empty() {
            continue;
        }
        let sib_proj =
            Ty::new_projection_from_args(tcx, ty::IsRigid::No, tr_item_did, trait_ref.args);
        let sib_ty = compat::type_of(tcx, item.def_id);
        repl.insert(sib_proj, sib_ty);
    }

    let mut folder = ReplaceMapFolder { tcx, repl };
    compat::item_bounds(tcx, assoc_did, trait_ref.args)
        .into_iter()
        .map(|c| c.fold_with(&mut folder))
        .collect()
}

/// `Ty` substitution folder replacing mapped projection types with their RHSs.
struct ReplaceMapFolder<'tcx> {
    tcx: TyCtxt<'tcx>,
    repl: HashMap<Ty<'tcx>, Ty<'tcx>>,
}

impl<'tcx> TypeFolder<TyCtxt<'tcx>> for ReplaceMapFolder<'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn fold_ty(&mut self, ty: Ty<'tcx>) -> Ty<'tcx> {
        if let Some(&to) = self.repl.get(&ty) {
            to
        } else {
            ty.super_fold_with(self)
        }
    }
}

/// Whether `ty` contains `target_adt` anywhere in its type tree.
pub(super) fn ty_mentions_adt<'tcx>(ty: Ty<'tcx>, target_adt: DefId) -> bool {
    find_hole_ty_in(ty, target_adt).is_some()
}

/// Find the exact instantiated `Hole<...>` `Ty<'tcx>` inside `ty`.
pub(super) fn find_hole_ty_in<'tcx>(ty: Ty<'tcx>, target_adt: DefId) -> Option<Ty<'tcx>> {
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            if adt.did() == target_adt {
                return Some(ty);
            }
            args.types().find_map(|t| find_hole_ty_in(t, target_adt))
        }
        TyKind::Alias(_, alias) => alias.args.types().find_map(|t| find_hole_ty_in(t, target_adt)),
        TyKind::Tuple(tys) => tys.iter().find_map(|t| find_hole_ty_in(t, target_adt)),
        TyKind::Ref(_, inner, _) | TyKind::Slice(inner) | TyKind::Array(inner, _) => {
            find_hole_ty_in(*inner, target_adt)
        }
        _ => None,
    }
}

/// Find `target_adt` inside any clause in `clauses`.
pub(super) fn find_hole_ty_in_clauses<'tcx>(
    clauses: &[ty::Clause<'tcx>],
    target_adt: DefId,
) -> Option<Ty<'tcx>> {
    for &c in clauses {
        if let Some(found) = find_hole_ty_in_clause(c, target_adt) {
            return Some(found);
        }
    }
    None
}

/// Find `target_adt` inside one `ty::Clause`.
pub(super) fn find_hole_ty_in_clause<'tcx>(
    clause: ty::Clause<'tcx>,
    target_adt: DefId,
) -> Option<Ty<'tcx>> {
    match clause.kind().skip_binder() {
        ty::ClauseKind::Trait(tp) => tp
            .trait_ref
            .args
            .types()
            .find_map(|t| find_hole_ty_in(t, target_adt)),
        ty::ClauseKind::Projection(pp) => pp
            .projection_term
            .args
            .types()
            .find_map(|t| find_hole_ty_in(t, target_adt))
            .or_else(|| pp.term.as_type().and_then(|t| find_hole_ty_in(t, target_adt))),
        ty::ClauseKind::TypeOutlives(to) => find_hole_ty_in(to.0, target_adt),
        _ => None,
    }
}

/// Whether `clause` mentions `target_adt`.
pub(super) fn clause_mentions_adt<'tcx>(clause: ty::Clause<'tcx>, target_adt: DefId) -> bool {
    find_hole_ty_in_clause(clause, target_adt).is_some()
}
