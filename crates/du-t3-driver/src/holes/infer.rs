//! Backwards trait-obligation inference for named typed holes (`?name`).
//!
//! Starts from [`super::site::resolve_site`] (O(1) via `HoleExpr::enclosing`),
//! gathers all root `item_bounds`, super-expression ADT / projection
//! predicates, and enclosing `impl` `where`-clauses mentioning the hole,
//! back-chains unique concrete impls, reduces `direct` obligations via
//! [`super::lattice::reduce_direct`], and prunes redundant `indirect` clauses.

use std::collections::VecDeque;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    self, ParamEnv, Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable,
};

use crate::compat;
use crate::program::{ExprKind, Program};

use super::site::{
    clause_mentions_adt, find_hole_ty_in, find_hole_ty_in_clauses, resolve_site, ty_mentions_adt,
};
use super::{DirectObligation, HoleGoal, HoleInfo, HoleSite, IndirectObligation, lattice};

/// Infer the exact [`HoleSite`] and backwards [`HoleGoal`] (`direct` +
/// `indirect`) for `hole` in the `'tcx` domain.
pub(crate) fn infer_hole_goal<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleInfo<'tcx>,
) -> (Option<HoleSite<'tcx>>, HoleGoal<'tcx>) {
    let Some(resolved) = resolve_site(tcx, prog, hole) else {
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

    walk_super_exprs(
        tcx,
        prog,
        resolved.enclosing_expr,
        hole_struct,
        &mut worklist,
        &mut seen,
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
    let mut indirect_raw: Vec<IndirectObligation<'tcx>> = Vec::new();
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
                if is_ignorable_super_trait(tcx, prog, tr_did) {
                    continue;
                }
                if prog.can_call_to_owner.contains_key(&tr_did) {
                    for (hdr_c, _) in compat::explicit_predicates_of(tcx, tr_did) {
                        let inst = compat::instantiate_clause(tcx, hdr_c, tp.trait_ref.args);
                        if clause_mentions_adt(inst, hole_struct) {
                            push_unique(&mut worklist, &mut seen, inst);
                        }
                    }
                    push_indirect(
                        &mut indirect_raw,
                        IndirectObligation::CanCall {
                            callee_trait: tr_did,
                            trait_ref: tp.trait_ref,
                        },
                    );
                    continue;
                }
                if tr_did == prog.kernel.is_def_eq {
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
                            if clause_mentions_adt(inst, hole_struct) {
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
                        if clause_mentions_adt(sub, hole_struct) {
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
                if pp.projection_term.self_ty() == hole_ty {
                    direct_raw.push(clause);
                    continue;
                }
                if let ty::AliasTermKind::ProjectionTy { def_id: assoc_did } =
                    pp.projection_term.kind
                {
                    let assoc_name = tcx.item_name(assoc_did);
                    if matches!(
                        assoc_name.as_str(),
                        "__DttExprKind" | "__DttEvalOut" | "Type" | "Elim" | "Result"
                    ) {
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

/// Walk every super-expression node from `ty` down to `hole_struct`, pushing
/// wrapping ADT / trait-projection obligations onto `worklist`.
fn walk_super_exprs<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
    hole_struct: DefId,
    worklist: &mut VecDeque<ty::Clause<'tcx>>,
    seen: &mut Vec<ty::Clause<'tcx>>,
) {
    if !ty_mentions_adt(ty, hole_struct) {
        return;
    }
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            if adt.did() == hole_struct {
                return;
            }
            let owner = adt_bounds_owner(prog, adt.did());
            for (c, _) in compat::explicit_predicates_of(tcx, owner) {
                let inst = compat::instantiate_clause(tcx, c, args);
                if clause_mentions_adt(inst, hole_struct) {
                    push_unique(worklist, seen, inst);
                }
            }
            if let Some(entry) = prog.exprs.get(&adt.did()) {
                let cc_did = match &entry.kind {
                    ExprKind::ZfnApp(app) => app
                        .fn_term
                        .target
                        .as_zfn()
                        .and_then(|zid| prog.zfns.get(&zid))
                        .and_then(|z| z.can_call),
                    ExprKind::PiApp(app) => prog
                        .decl_zfns
                        .get(&app.sig.mod_id)
                        .and_then(|d| d.can_call),
                    _ => None,
                };
                if let Some(cc_did) = cc_did {
                    let mut cc_args: Vec<ty::GenericArg<'tcx>> =
                        Vec::with_capacity(args.len() + 1);
                    cc_args.push(ty::GenericArg::from(tcx.types.unit));
                    cc_args.extend(args.iter());
                    let tr = ty::TraitRef::new(tcx, cc_did, cc_args);
                    let clause = compat::mk_clause(
                        tcx,
                        ty::ClauseKind::Trait(ty::TraitPredicate {
                            trait_ref: tr,
                            polarity: ty::PredicatePolarity::Positive,
                        }),
                    );
                    push_unique(worklist, seen, clause);
                }
            }
            for child in args.types() {
                walk_super_exprs(tcx, prog, child, hole_struct, worklist, seen);
            }
        }
        TyKind::Alias(_, alias) => {
            if let ty::AliasTyKind::Projection { def_id: assoc_did } = alias.kind {
                let trait_did = tcx.parent(assoc_did);
                let trait_ref = ty::TraitRef::new_from_args(tcx, trait_did, alias.args);
                if prog.can_call_out_to_owner.contains_key(&assoc_did) {
                    let clause = compat::mk_clause(
                        tcx,
                        ty::ClauseKind::Trait(ty::TraitPredicate {
                            trait_ref,
                            polarity: ty::PredicatePolarity::Positive,
                        }),
                    );
                    push_unique(worklist, seen, clause);
                } else if !is_ignorable_super_trait(tcx, prog, trait_did)
                    && assoc_did != prog.kernel.eval_out_assoc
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
                    if clause_mentions_adt(inst, hole_struct) {
                        push_unique(worklist, seen, inst);
                    }
                }
            }
            for child in alias.args.types() {
                walk_super_exprs(tcx, prog, child, hole_struct, worklist, seen);
            }
        }
        TyKind::Tuple(tys) => {
            for child in tys.iter() {
                walk_super_exprs(tcx, prog, child, hole_struct, worklist, seen);
            }
        }
        _ => {}
    }
}

/// Remove redundant `IndirectObligation::Clause` entries already entailed by
/// `ambient_env ∪ direct ∪ CanCall`.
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
        if let IndirectObligation::CanCall {
            callee_trait,
            trait_ref,
        } = ind
        {
            assumed.push(compat::mk_clause(
                tcx,
                ty::ClauseKind::Trait(ty::TraitPredicate {
                    trait_ref: *trait_ref,
                    polarity: ty::PredicatePolarity::Positive,
                }),
            ));
            let out_assoc = match prog.can_call_to_owner.get(callee_trait) {
                Some(&crate::program::CanCallOwner::Zfn(zid)) => {
                    prog.zfns.get(&zid).and_then(|z| z.out_assoc)
                }
                Some(&crate::program::CanCallOwner::DeclZfn(did)) => {
                    prog.decl_zfns.get(&did).and_then(|d| d.out_assoc)
                }
                None => None,
            };
            if let Some(out_assoc) = out_assoc {
                assumed.extend(compat::item_bounds(tcx, out_assoc, trait_ref.args));
            }
        }
    }
    let combined_env = compat::elaborated_param_env(tcx, assumed);
    let mut non_defeq_clauses: Vec<ty::Clause<'tcx>> =
        combined_env.caller_bounds().iter().collect();
    let mut kept_non_defeq = Vec::with_capacity(raw.len());
    let mut pending_defeq = Vec::new();
    for ind in raw {
        match ind {
            IndirectObligation::CanCall { .. } => {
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
/// parameter bounds of `adt_did`.
fn adt_bounds_owner<'tcx>(prog: &Program<'tcx>, adt_did: DefId) -> DefId {
    if let Some(entry) = prog.exprs.get(&adt_did) {
        match entry.kind {
            ExprKind::ZenumCtor(_) | ExprKind::ZstructData(_) | ExprKind::PiLambda(_) => {
                return entry.impl_def_id;
            }
            _ => {}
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
}

/// Whether `clause` is an internal match/block/struct-lit dispatch predicate
/// emitted on an enclosing `impl`'s `where`-clause.
fn is_internal_dispatch_clause<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    clause: ty::Clause<'tcx>,
) -> bool {
    let is_dispatch_assoc = |assoc_did: DefId| -> bool {
        prog.elim_assoc_to_domain.contains_key(&assoc_did)
            || prog.arm_check_to_match.contains_key(&tcx.parent(assoc_did))
    };
    match clause.kind().skip_binder() {
        ty::ClauseKind::Trait(tp) => {
            if is_ignorable_super_trait(tcx, prog, tp.def_id()) {
                return true;
            }
            if let Some((assoc_did, _)) = compat::as_projection(tp.self_ty()) {
                if is_dispatch_assoc(assoc_did) {
                    return true;
                }
            }
            false
        }
        ty::ClauseKind::Projection(pp) => {
            if let Some((assoc_did, _)) = compat::as_projection(pp.projection_term.self_ty()) {
                if is_dispatch_assoc(assoc_did) {
                    return true;
                }
            }
            false
        }
        _ => false,
    }
}

/// Whether `self_ty` is a canonical introduction (`ZenumCtor`, `ZstructData`,
/// `PiLambda`) belonging to the domain of `as_trait_did`.
fn is_same_domain_ctor_check<'tcx>(
    prog: &Program<'tcx>,
    as_trait_did: DefId,
    self_ty: Ty<'tcx>,
) -> bool {
    let Some(&dom_id) = prog.as_trait_to_domain.get(&as_trait_did) else {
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
