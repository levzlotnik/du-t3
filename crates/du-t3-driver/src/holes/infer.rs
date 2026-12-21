//! Backwards trait-obligation inference for named typed holes (`?name`).
//!
//! Starts from [`super::site::resolve_site`] (O(1) via `HoleExpr::enclosing`),
//! gathers all root `item_bounds`, super-expression ADT / `zfn` / projection
//! predicates, and enclosing `impl` `where`-clauses mentioning the hole,
//! back-chains unique concrete impls, reduces `direct` obligations via
//! [`super::lattice::reduce_direct`], and prunes redundant `indirect` clauses.

use std::collections::VecDeque;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    self, EarlyBinder, ParamEnv, Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable,
};

use crate::compat;
use crate::program::{DeclZfnId, ExprKind, Program, ZfnId};

use super::site::{
    ResolvedSite, clause_mentions_adt, find_hole_ty_in, find_hole_ty_in_clauses, ty_mentions_adt,
};
use super::{DirectObligation, HoleGoal, HoleInfo, HoleSite, IndirectObligation, lattice};

/// Infer the exact [`HoleSite`] and backwards [`HoleGoal`] (`direct` +
/// `indirect`) for `hole` in the `'tcx` domain from an already-resolved site.
pub(crate) fn infer_hole_goal<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleInfo<'tcx>,
    resolved: Option<ResolvedSite<'tcx>>,
) -> (Option<HoleSite<'tcx>>, HoleGoal<'tcx>) {
    let Some(resolved) = resolved else {
        return (None, HoleGoal::default());
    };

    let hole_struct = hole.hole_struct;
    let Some(hole_ty) = find_hole_ty_in(resolved.enclosing_expr, hole_struct)
        .or_else(|| find_hole_ty_in_clauses(&resolved.extra_where, hole_struct))
    else {
        return (Some(resolved.site), HoleGoal::default());
    };

    let mut ambient_clauses: Vec<ty::Clause<'tcx>> = Vec::new();
    let mut impl_where_mentioning: Vec<ty::Clause<'tcx>> = Vec::new();
    for (c, _) in compat::explicit_predicates_of(tcx, resolved.impl_did) {
        if clause_mentions_adt(c, hole_struct) {
            if resolved.include_impl_where {
                impl_where_mentioning.push(c);
            }
        } else {
            ambient_clauses.push(c);
        }
    }
    for c in resolved.extra_where {
        if clause_mentions_adt(c, hole_struct) {
            impl_where_mentioning.push(c);
        }
    }
    if matches!(
        resolved.site,
        HoleSite::LetRhs { .. } | HoleSite::BlockTail { .. }
    ) {
        let block_tr = compat::impl_trait_ref(tcx, resolved.impl_did);
        ambient_clauses.push(compat::mk_clause(
            tcx,
            ty::ClauseKind::Trait(ty::TraitPredicate {
                trait_ref: block_tr,
                polarity: ty::PredicatePolarity::Positive,
            }),
        ));
    }
    let ambient_env = compat::elaborated_param_env(tcx, ambient_clauses.iter().copied());

    let mut worklist: VecDeque<ty::Clause<'tcx>> = VecDeque::new();
    let mut seen: Vec<ty::Clause<'tcx>> = Vec::new();
    let mut indirect_raw: Vec<IndirectObligation<'tcx>> = Vec::new();

    walk_super_exprs(
        tcx,
        prog,
        hole.owner_fn,
        resolved.enclosing_expr,
        hole_struct,
        &mut worklist,
        &mut seen,
        &mut indirect_raw,
    );

    for c in resolved.root_clauses {
        if clause_mentions_adt(c, hole_struct) {
            push_unique(&mut worklist, &mut seen, c);
        }
    }
    for c in impl_where_mentioning {
        if !is_internal_dispatch_clause(tcx, prog, c) {
            push_unique(&mut worklist, &mut seen, c);
        }
    }

    let mut direct_raw: Vec<ty::Clause<'tcx>> = Vec::new();
    let mut steps = 0usize;

    while let Some(clause) = worklist.pop_front() {
        steps += 1;
        if steps > 96 {
            break;
        }
        let clause = normalize_clause_match_inputs(tcx, prog, ambient_env, clause);
        if !clause_mentions_adt(clause, hole_struct) {
            continue;
        }

        match clause.kind().skip_binder() {
            ty::ClauseKind::Trait(tp) => {
                let tr_did = tp.def_id();
                if tp.self_ty() == hole_ty {
                    if !lattice::is_internal_supertrait(tcx, prog, tr_did) {
                        direct_raw.push(clause);
                    }
                    continue;
                }
                if let Some((nf_did, inner)) = compat::as_projection(tp.self_ty()) {
                    if nf_did == prog.kernel.nf_assoc
                        && inner == hole_ty
                        && prog.canonical_to_domain.contains_key(&tr_did)
                    {
                        direct_raw.push(clause);
                        continue;
                    }
                }
                if is_ignorable_super_trait(tcx, prog, tr_did) {
                    continue;
                }
                if tr_did == prog.kernel.below_lookup {
                    if tp.trait_ref.args.types().nth(1) == Some(hole_ty) {
                        if let Some(scrut_clause) =
                            below_lookup_scrutinee_clause(tcx, prog, hole, hole_ty, resolved.impl_did)
                        {
                            direct_raw.push(scrut_clause);
                        }
                    }
                    push_indirect(&mut indirect_raw, IndirectObligation::Clause(clause));
                    continue;
                }
                if tr_did == prog.kernel.is_def_eq {
                    if is_direct_hole_atb_def_eq(tcx, prog, hole_ty, tp.self_ty()) {
                        direct_raw.push(clause);
                        continue;
                    }
                    if let Some(rhs) = tp.trait_ref.args.types().nth(1) {
                        push_indirect(
                            &mut indirect_raw,
                            IndirectObligation::DefEq {
                                lhs: tp.self_ty(),
                                rhs,
                            },
                        );
                    }
                    continue;
                }
                if is_same_domain_ctor_check(prog, tr_did, tp.self_ty()) {
                    if let TyKind::Adt(adt, args) = tp.self_ty().kind() {
                        let owner = adt_bounds_owner(prog, adt.did());
                        for (c, _) in compat::explicit_predicates_of(tcx, owner) {
                            let inst = compat::instantiate_clause(tcx, c, args);
                            if clause_mentions_adt(inst, hole_struct)
                                && !is_internal_dispatch_clause(tcx, prog, inst)
                            {
                                push_unique(&mut worklist, &mut seen, inst);
                            }
                        }
                    }
                    continue;
                }
                if let Some(sub_clauses) =
                    compat::unique_impl_obligations(tcx, ambient_env, tp.trait_ref)
                {
                    let mut pushed_any = false;
                    for sub in sub_clauses {
                        if clause_mentions_adt(sub, hole_struct)
                            && !is_internal_dispatch_clause(tcx, prog, sub)
                        {
                            push_unique(&mut worklist, &mut seen, sub);
                            pushed_any = true;
                        }
                    }
                    if pushed_any {
                        continue;
                    }
                }
                push_indirect(&mut indirect_raw, IndirectObligation::Clause(clause));
            }
            ty::ClauseKind::Projection(pp) => {
                let unwrapped_self = match compat::as_projection(pp.projection_term.self_ty()) {
                    Some((nf_did, inner)) if nf_did == prog.kernel.nf_assoc => inner,
                    _ => pp.projection_term.self_ty(),
                };
                if unwrapped_self == hole_ty {
                    direct_raw.push(clause);
                    continue;
                }
                if let ty::AliasTermKind::ProjectionTy { def_id: assoc_did } =
                    pp.projection_term.kind
                {
                    if is_internal_assoc(tcx, prog, assoc_did) {
                        continue;
                    }
                    let tr_did = tcx.parent(assoc_did);
                    if is_ignorable_super_trait(tcx, prog, tr_did) {
                        continue;
                    }
                }
                push_indirect(&mut indirect_raw, IndirectObligation::Clause(clause));
            }
            ty::ClauseKind::TypeOutlives(to) => {
                if to.0 == hole_ty {
                    direct_raw.push(clause);
                } else {
                    push_indirect(&mut indirect_raw, IndirectObligation::Clause(clause));
                }
            }
            _ => {}
        }
    }

    let direct =
        lattice::extract_direct_from_clauses(tcx, prog, ambient_env, hole_ty, &direct_raw);
    let indirect = prune_indirect(tcx, prog, ambient_env, hole_ty, &direct, indirect_raw);

    (Some(resolved.site), HoleGoal { direct, indirect })
}

/// Whether `lhs` is an index projection `<hole_ty as Dom::Intro>::Idx` (or on
/// `Dom::{Elim, Value, Canonical, Term}`), meaning `lhs: IsDefEq<rhs>` is a
/// direct ATB constraint on `hole_ty`.
fn is_direct_hole_atb_def_eq<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_ty: Ty<'tcx>,
    lhs: Ty<'tcx>,
) -> bool {
    let Some((assoc_did, self_ty)) = compat::as_projection(lhs) else {
        return false;
    };
    let unwrapped_self = match compat::as_projection(self_ty) {
        Some((nf_did, inner)) if nf_did == prog.kernel.nf_assoc => inner,
        _ => self_ty,
    };
    if unwrapped_self != hole_ty {
        return false;
    }
    let proj_trait = tcx.parent(assoc_did);
    prog.intro_to_domain.contains_key(&proj_trait)
        || prog.elim_to_domain.contains_key(&proj_trait)
        || prog.domain_judgement_to_domain(proj_trait).is_some()
}

/// Whether `assoc_did` is an internal kernel/ABI associated type that should
/// never surface as an indirect projection obligation.
fn is_internal_assoc(tcx: TyCtxt<'_>, prog: &Program<'_>, assoc_did: DefId) -> bool {
    let k = &prog.kernel;
    assoc_did == k.expr_kind_assoc
        || assoc_did == k.nf_assoc
        || assoc_did == k.infer_type_assoc
        || assoc_did == k.below_pair_fst_assoc
        || prog.elim_assoc_to_domain.contains_key(&assoc_did)
        || prog.large_unwrap_to_domain.contains_key(&assoc_did)
        || prog.arm_check_to_match.contains_key(&tcx.parent(assoc_did))
}

/// Walk every super-expression node from `ty` down to `hole_struct`, pushing
/// wrapping ADT / `zfn` / trait-projection obligations onto `worklist`.
fn walk_super_exprs<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    owner_fn: ZfnId,
    ty: Ty<'tcx>,
    hole_struct: DefId,
    worklist: &mut VecDeque<ty::Clause<'tcx>>,
    seen: &mut Vec<ty::Clause<'tcx>>,
    indirect_raw: &mut Vec<IndirectObligation<'tcx>>,
) {
    if !ty_mentions_adt(ty, hole_struct) {
        return;
    }
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            let did = adt.did();
            if did == hole_struct {
                return;
            }
            if let Some(&zid) = prog.app_struct_to_zfn.get(&did) {
                if let Some(zfn) = prog.zfns.get(&zid) {
                    if let Some(bounds_impl) = zfn.normal_form_impl.or(zfn.infer_impl) {
                        for (c, _) in compat::explicit_predicates_of(tcx, bounds_impl) {
                            let inst = compat::instantiate_clause(tcx, c, args);
                            if clause_mentions_adt(inst, hole_struct)
                                && !is_internal_dispatch_clause(tcx, prog, inst)
                            {
                                push_unique(worklist, seen, inst);
                            }
                        }
                    }
                }
                push_indirect(
                    indirect_raw,
                    IndirectObligation::Call {
                        callee: zid,
                        call_ty: ty,
                    },
                );
            } else {
                let owner = adt_bounds_owner(prog, did);
                for (c, _) in compat::explicit_predicates_of(tcx, owner) {
                    let inst = compat::instantiate_clause(tcx, c, args);
                    if clause_mentions_adt(inst, hole_struct)
                        && !is_internal_dispatch_clause(tcx, prog, inst)
                    {
                        push_unique(worklist, seen, inst);
                    }
                }
                if let Some(entry) = prog.exprs.get(&did) {
                    if let ExprKind::PiApp(pi_app) = &entry.kind {
                        if tcx.opt_parent(pi_app.sig.mod_id.0) == Some(owner_fn.0) {
                            push_indirect(
                                indirect_raw,
                                IndirectObligation::Call {
                                    callee: owner_fn,
                                    call_ty: ty,
                                },
                            );
                        }
                    }
                }
            }
            for child in args.types() {
                walk_super_exprs(
                    tcx,
                    prog,
                    owner_fn,
                    child,
                    hole_struct,
                    worklist,
                    seen,
                    indirect_raw,
                );
            }
        }
        TyKind::Alias(_, alias) => {
            if let ty::AliasTyKind::Projection { def_id: assoc_did } = alias.kind {
                let trait_did = tcx.parent(assoc_did);
                let trait_parent = tcx.opt_parent(trait_did);
                let handled_cancall = if let Some(parent_mod) = trait_parent {
                    if let Some(zfn) = prog.zfns.get(&ZfnId(parent_mod)) {
                        if let Some(bounds_impl) = zfn.normal_form_impl.or(zfn.infer_impl) {
                            let call_args =
                                tcx.mk_args_from_iter(alias.args.iter().skip(1));
                            if tcx.generics_of(bounds_impl).own_params.len() == call_args.len() {
                                for (c, _) in compat::explicit_predicates_of(tcx, bounds_impl) {
                                    let inst = compat::instantiate_clause(tcx, c, call_args);
                                    if clause_mentions_adt(inst, hole_struct)
                                        && !is_internal_dispatch_clause(tcx, prog, inst)
                                    {
                                        push_unique(worklist, seen, inst);
                                    }
                                }
                                push_indirect(
                                    indirect_raw,
                                    IndirectObligation::Call {
                                        callee: zfn.id,
                                        call_ty: ty,
                                    },
                                );
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else if let Some(decl) = prog.decl_zfns.get(&DeclZfnId(parent_mod)) {
                        if let Some(bounds_impl) = decl.app_normal_form_impl {
                            let call_args =
                                tcx.mk_args_from_iter(alias.args.iter().skip(1));
                            if tcx.generics_of(bounds_impl).own_params.len() == call_args.len() {
                                for (c, _) in compat::explicit_predicates_of(tcx, bounds_impl) {
                                    let inst = compat::instantiate_clause(tcx, c, call_args);
                                    if clause_mentions_adt(inst, hole_struct)
                                        && !is_internal_dispatch_clause(tcx, prog, inst)
                                    {
                                        push_unique(worklist, seen, inst);
                                    }
                                }
                                if tcx.opt_parent(decl.id.0) == Some(owner_fn.0) {
                                    push_indirect(
                                        indirect_raw,
                                        IndirectObligation::Call {
                                            callee: owner_fn,
                                            call_ty: ty,
                                        },
                                    );
                                }
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };
                if !handled_cancall {
                    let trait_ref = ty::TraitRef::new_from_args(tcx, trait_did, alias.args);
                    if !is_ignorable_super_trait(tcx, prog, trait_did)
                        && !is_internal_assoc(tcx, prog, assoc_did)
                    {
                        let clause = compat::mk_clause(
                            tcx,
                            ty::ClauseKind::Trait(ty::TraitPredicate {
                                trait_ref,
                                polarity: ty::PredicatePolarity::Positive,
                            }),
                        );
                        push_unique(worklist, seen, clause);
                    }
                    for (c, _) in compat::explicit_predicates_of(tcx, trait_did) {
                        let inst = compat::instantiate_clause(tcx, c, alias.args);
                        if clause_mentions_adt(inst, hole_struct)
                            && !is_internal_dispatch_clause(tcx, prog, inst)
                        {
                            push_unique(worklist, seen, inst);
                        }
                    }
                }
            }
            for child in alias.args.types() {
                walk_super_exprs(
                    tcx,
                    prog,
                    owner_fn,
                    child,
                    hole_struct,
                    worklist,
                    seen,
                    indirect_raw,
                );
            }
        }
        TyKind::Tuple(tys) => {
            for child in tys.iter() {
                walk_super_exprs(
                    tcx,
                    prog,
                    owner_fn,
                    child,
                    hole_struct,
                    worklist,
                    seen,
                    indirect_raw,
                );
            }
        }
        _ => {}
    }
}

/// Assume the return judgement of an enclosing `zfn` call `Call { callee, call_ty }`
/// in `assumed` so redundant outer `call_ty: Dom::Value<...>` clauses are pruned.
fn assume_zfn_call_return<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    callee: crate::program::ZfnId,
    call_ty: Ty<'tcx>,
    assumed: &mut Vec<ty::Clause<'tcx>>,
) {
    assumed.push(compat::mk_clause(
        tcx,
        ty::ClauseKind::Trait(ty::TraitPredicate {
            trait_ref: ty::TraitRef::new(tcx, prog.kernel.has_eval_trait, [call_ty]),
            polarity: ty::PredicatePolarity::Positive,
        }),
    ));
    let Some(zfn) = prog.zfns.get(&callee) else {
        return;
    };
    if zfn.type_impl.is_some() {
        assumed.push(compat::mk_clause(
            tcx,
            ty::ClauseKind::Trait(ty::TraitPredicate {
                trait_ref: ty::TraitRef::new(tcx, prog.kernel.type_trait, [call_ty]),
                polarity: ty::PredicatePolarity::Positive,
            }),
        ));
    }
    let TyKind::Adt(_, call_args) = call_ty.kind() else {
        return;
    };
    let Some(infer_impl) = zfn.infer_impl else {
        return;
    };
    let Some((_, raw_ret_ty, _)) =
        compat::impl_assoc_type_by_def(tcx, infer_impl, prog.kernel.infer_type_assoc)
    else {
        return;
    };
    let inst_ret_ty = EarlyBinder::bind(tcx, raw_ret_ty)
        .instantiate(tcx, call_args)
        .skip_normalization();
    assumed.push(compat::mk_clause(
        tcx,
        ty::ClauseKind::Trait(ty::TraitPredicate {
            trait_ref: ty::TraitRef::new(tcx, prog.kernel.type_check, [call_ty, inst_ret_ty]),
            polarity: ty::PredicatePolarity::Positive,
        }),
    ));
    if let TyKind::Adt(ret_adt, ret_args) = inst_ret_ty.kind() {
        if let Some(&dom_id) = prog.as_type_to_domain.get(&ret_adt.did()) {
            if let Some(dom) = prog.domain(dom_id) {
                let val_arity = tcx
                    .generics_of(dom.value_trait())
                    .own_params
                    .len()
                    .saturating_sub(1);
                if ret_args.len() >= val_arity {
                    let val_args = tcx.mk_args_from_iter(
                        std::iter::once(ty::GenericArg::from(call_ty))
                            .chain(ret_args.iter().take(val_arity)),
                    );
                    assumed.push(compat::mk_clause(
                        tcx,
                        ty::ClauseKind::Trait(ty::TraitPredicate {
                            trait_ref: ty::TraitRef::new_from_args(
                                tcx,
                                dom.value_trait(),
                                val_args,
                            ),
                            polarity: ty::PredicatePolarity::Positive,
                        }),
                    ));
                    if let Some(intro_impl) = zfn.intro_impl {
                        let intro_tr = ty::TraitRef::new_from_args(
                            tcx,
                            dom.intro_trait(),
                            val_args,
                        );
                        assumed.push(compat::mk_clause(
                            tcx,
                            ty::ClauseKind::Trait(ty::TraitPredicate {
                                trait_ref: intro_tr,
                                polarity: ty::PredicatePolarity::Positive,
                            }),
                        ));
                        for item in tcx.associated_items(intro_impl).in_definition_order() {
                            let Some(tr_assoc) = item.trait_item_def_id() else {
                                continue;
                            };
                            let raw_idx = compat::type_of(tcx, item.def_id);
                            let inst_idx = EarlyBinder::bind(tcx, raw_idx)
                                .instantiate(tcx, call_args)
                                .skip_normalization();
                            let proj = Ty::new_projection_from_args(
                                tcx,
                                ty::IsRigid::No,
                                tr_assoc,
                                val_args,
                            );
                            assumed.push(compat::mk_clause(
                                tcx,
                                ty::ClauseKind::Trait(ty::TraitPredicate {
                                    trait_ref: ty::TraitRef::new(
                                        tcx,
                                        prog.kernel.is_def_eq,
                                        [proj, inst_idx],
                                    ),
                                    polarity: ty::PredicatePolarity::Positive,
                                }),
                            ));
                        }
                    }
                }
            }
        }
    }
}

/// Remove redundant `IndirectObligation::Clause` entries already entailed by
/// `ambient_env ∪ direct ∪ Call`.
fn prune_indirect<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ambient_env: ParamEnv<'tcx>,
    hole_ty: Ty<'tcx>,
    direct: &[DirectObligation<'tcx>],
    raw: Vec<IndirectObligation<'tcx>>,
) -> Vec<IndirectObligation<'tcx>> {
    if raw.is_empty() {
        return raw;
    }
    let mut assumed: Vec<ty::Clause<'tcx>> = ambient_env.caller_bounds().iter().collect();
    for d in direct {
        assumed.extend(lattice::direct_to_clauses(tcx, prog, hole_ty, d));
    }
    for ind in &raw {
        if let IndirectObligation::Call { callee, call_ty } = ind {
            assume_zfn_call_return(tcx, prog, *callee, *call_ty, &mut assumed);
        }
    }
    let combined_env = compat::elaborated_param_env(tcx, assumed);
    let mut non_defeq_clauses: Vec<ty::Clause<'tcx>> =
        combined_env.caller_bounds().iter().collect();
    let mut kept_non_defeq = Vec::with_capacity(raw.len());
    let mut pending_defeq = Vec::new();
    for ind in raw {
        match ind {
            IndirectObligation::Call { .. } => {
                push_indirect(&mut kept_non_defeq, ind);
            }
            IndirectObligation::Clause(c) => {
                if !compat::predicate_must_hold(tcx, combined_env, c.as_predicate()) {
                    non_defeq_clauses.push(c);
                    push_indirect(&mut kept_non_defeq, IndirectObligation::Clause(c));
                }
            }
            IndirectObligation::DefEq { lhs, rhs } => {
                pending_defeq.push((lhs, rhs));
            }
        }
    }
    let defeq_env = compat::elaborated_param_env(tcx, non_defeq_clauses);
    for (lhs, rhs) in pending_defeq {
        let tr = ty::TraitRef::new(tcx, prog.kernel.is_def_eq, [lhs, rhs]);
        let pred = compat::mk_clause(
            tcx,
            ty::ClauseKind::Trait(ty::TraitPredicate {
                trait_ref: tr,
                polarity: ty::PredicatePolarity::Positive,
            }),
        )
        .as_predicate();
        if !compat::predicate_must_hold(tcx, defeq_env, pred) {
            push_indirect(&mut kept_non_defeq, IndirectObligation::DefEq { lhs, rhs });
        }
    }
    kept_non_defeq
}

/// Select the `DefId` whose `explicit_predicates_of` carries the declared
/// surface (`Value` / `Interface`) parameter bounds of `adt_did`.
fn adt_bounds_owner<'tcx>(prog: &Program<'tcx>, adt_did: DefId) -> DefId {
    if let Some(&(zid, idx)) = prog.ctor_to_zenum.get(&adt_did) {
        if let Some(c) = prog.zenums.get(&zid).and_then(|z| z.ctors.get(idx)) {
            if let Some(owner) = c.normal_form_impl.or(c.infer_impl) {
                return owner;
            }
        }
    }
    if let Some(entry) = prog.exprs.get(&adt_did) {
        if let ExprKind::ZstructData(d) = &entry.kind {
            if let Some(s) = prog.zstructs.get(&d.of.mod_id) {
                if s.data == adt_did {
                    if let Some(owner) = s.data_normal_form_impl.or(s.data_infer_impl) {
                        return owner;
                    }
                }
            }
        }
        if let ExprKind::PiApp(pi_app) = &entry.kind {
            if let Some(d) = prog.decl_zfns.get(&pi_app.sig.mod_id) {
                if let Some(owner) = d.app_normal_form_impl {
                    return owner;
                }
            }
        }
    }
    adt_did
}

/// Whether `tr_did` is internal ABI plumbing on super-expressions that should
/// never surface in `goal.indirect`.
fn is_ignorable_super_trait(tcx: TyCtxt<'_>, prog: &Program<'_>, tr_did: DefId) -> bool {
    lattice::is_internal_supertrait(tcx, prog, tr_did)
        || prog.arm_check_to_match.contains_key(&tr_did)
        || prog.compute_block_to_block.contains_key(&tr_did)
        || prog.capture_to_block.contains_key(&tr_did)
        || prog.return_check_to_zfn.contains_key(&tr_did)
        || prog.return_check_to_sig.contains_key(&tr_did)
        || prog.match_input_to_match.contains_key(&tr_did)
        || prog.brec_step_to_zenum.contains_key(&tr_did)
        || tr_did == prog.kernel.below_pair_proj
}

/// Whether `clause` is an internal match/block/struct-lit/`__LocalEval` dispatch
/// predicate emitted on an enclosing `impl`'s `where`-clause.
fn is_internal_dispatch_clause<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    clause: ty::Clause<'tcx>,
) -> bool {
    let is_dispatch_ty = |ty: Ty<'tcx>| -> bool {
        match ty.kind() {
            TyKind::Alias(_, alias) => match alias.kind {
                ty::AliasTyKind::Free { def_id } => prog.step_alias_to_zfn.contains_key(&def_id),
                ty::AliasTyKind::Projection { def_id } => {
                    prog.elim_assoc_to_domain.contains_key(&def_id)
                        || prog.large_unwrap_to_domain.contains_key(&def_id)
                        || def_id == prog.kernel.below_pair_fst_assoc
                        || prog.arm_check_to_match.contains_key(&tcx.parent(def_id))
                }
                _ => false,
            },
            _ => false,
        }
    };
    match clause.kind().skip_binder() {
        ty::ClauseKind::Trait(tp) => {
            if matches!(tp.self_ty().kind(), TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator)
            {
                return true;
            }
            if is_ignorable_super_trait(tcx, prog, tp.def_id()) {
                return true;
            }
            if is_dispatch_ty(tp.self_ty()) {
                return true;
            }
            if let Some((assoc_did, inner)) = compat::as_projection(tp.self_ty()) {
                if assoc_did == prog.kernel.nf_assoc && is_dispatch_ty(inner) {
                    return true;
                }
            }
            false
        }
        ty::ClauseKind::Projection(pp) => is_dispatch_ty(pp.projection_term.self_ty()),
        _ => false,
    }
}

/// Whether `self_ty` is a canonical introduction (`ZenumCtor`, `ZstructData`,
/// `PiLambda`) belonging to the domain of `judgement_did`.
fn is_same_domain_ctor_check<'tcx>(
    prog: &Program<'tcx>,
    judgement_did: DefId,
    self_ty: Ty<'tcx>,
) -> bool {
    let Some(dom_id) = prog.domain_judgement_to_domain(judgement_did) else {
        return false;
    };
    let TyKind::Adt(adt, _) = self_ty.kind() else {
        return false;
    };
    let Some(entry) = prog.exprs.get(&adt.did()) else {
        return false;
    };
    match &entry.kind {
        ExprKind::ZenumCtor(c) => crate::program::DomainId::Zenum(c.of.mod_id) == dom_id,
        ExprKind::ZstructData(d) => crate::program::DomainId::Zstruct(d.of.mod_id) == dom_id,
        ExprKind::PiLambda(l) => crate::program::DomainId::DeclZfn(l.of.mod_id) == dom_id,
        _ => false,
    }
}

/// Normalize `_match_k::Input` projections inside a clause.
fn normalize_clause_match_inputs<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    clause: ty::Clause<'tcx>,
) -> ty::Clause<'tcx> {
    let mut folder = MatchInputNormFolder { tcx, prog, env };
    clause.fold_with(&mut folder)
}

/// Folder applying [`lattice::normalize_match_input_proj`] to every type.
struct MatchInputNormFolder<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    prog: &'a Program<'tcx>,
    env: ParamEnv<'tcx>,
}

impl<'a, 'tcx> TypeFolder<TyCtxt<'tcx>> for MatchInputNormFolder<'a, 'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn fold_ty(&mut self, ty: Ty<'tcx>) -> Ty<'tcx> {
        let norm = lattice::normalize_match_input_proj(self.tcx, self.prog, self.env, ty);
        if norm != ty {
            norm
        } else {
            ty.super_fold_with(self)
        }
    }
}

/// Recover the scrutinee domain `Value` obligation for `?hole` when `?hole`
/// appears as the target of `__Below: Dtt::BelowLookup<?hole>` inside a
/// course-of-values `below` function (`owner_fn`).
fn below_lookup_scrutinee_clause<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleInfo<'tcx>,
    hole_ty: Ty<'tcx>,
    site_impl_did: DefId,
) -> Option<ty::Clause<'tcx>> {
    let zfn = prog.zfns.get(&hole.owner_fn)?;
    let crate::program::ZfnBody::Match { match_id, .. } = zfn.body else {
        return None;
    };
    let m = prog.matches.get(&match_id)?;
    let dom = prog.domain(m.scrut_dom)?;
    let nf_impl = zfn.normal_form_impl.or(zfn.infer_impl)?;
    let scrut_name = match m.scrut {
        crate::program::MatchScrut::Param { name, .. } => name,
        _ => return None,
    };
    let scrut_param_idx = tcx
        .generics_of(nf_impl)
        .own_params
        .iter()
        .find(|p| p.name == scrut_name)
        .map(|p| p.index)?;

    let mut site_params = std::collections::HashMap::new();
    for p in &tcx.generics_of(site_impl_did).own_params {
        if matches!(p.kind, ty::GenericParamDefKind::Type { .. }) {
            site_params.insert(p.name, Ty::new_param(tcx, p.index, p.name));
        }
    }

    for (clause, _) in compat::explicit_predicates_of(tcx, nf_impl) {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        let TyKind::Param(p) = tp.self_ty().kind() else {
            continue;
        };
        if p.index != scrut_param_idx || tp.def_id() != dom.value_trait() {
            continue;
        }
        let mut new_args = Vec::with_capacity(tp.trait_ref.args.len());
        new_args.push(ty::GenericArg::from(hole_ty));
        for arg in tp.trait_ref.args.iter().skip(1) {
            if let Some(t) = arg.as_type() {
                let mapped = match t.kind() {
                    TyKind::Param(ap) => site_params.get(&ap.name).copied().unwrap_or(t),
                    _ => t,
                };
                new_args.push(ty::GenericArg::from(mapped));
            } else {
                new_args.push(arg);
            }
        }
        let tr = ty::TraitRef::new_from_args(tcx, dom.value_trait(), tcx.mk_args(&new_args));
        return Some(compat::mk_clause(
            tcx,
            ty::ClauseKind::Trait(ty::TraitPredicate {
                trait_ref: tr,
                polarity: ty::PredicatePolarity::Positive,
            }),
        ));
    }
    None
}

/// Push `clause` onto `worklist` if not already seen.
fn push_unique<'tcx>(
    worklist: &mut VecDeque<ty::Clause<'tcx>>,
    seen: &mut Vec<ty::Clause<'tcx>>,
    clause: ty::Clause<'tcx>,
) {
    if !seen.contains(&clause) {
        seen.push(clause);
        worklist.push_back(clause);
    }
}

/// Push an [`IndirectObligation`] deduplicated by equality.
fn push_indirect<'tcx>(out: &mut Vec<IndirectObligation<'tcx>>, ind: IndirectObligation<'tcx>) {
    if !out.contains(&ind) {
        out.push(ind);
    }
}
