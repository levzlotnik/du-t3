//! Meet-semilattice maximal-element reduction for [`DirectObligation`].
//!
//! Uses `rustc`'s own supertrait elaboration and trait solver
//! (`compat::elaborated_param_env` + `compat::predicate_must_hold`) so that
//! any strictly weaker supertrait (such as `OfType<TNat::AsType>` or
//! `TNat::Term` under `TNat::Value`) collapses automatically, while
//! incomparable bounds (such as `TNat::Value` + `MyUserspaceTrait`) both
//! remain maximal.

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, ParamEnv, Term, Ty, TyCtxt, TyKind, TypeVisitableExt};
use rustc_span::Symbol;

use crate::compat;
use crate::program::{DomainId, Program};

use super::DirectObligation;

/// Maximum number of direct obligations for which the pairwise entailment
/// matrix is still computed; above this cap the quadratic lattice reduction
/// is skipped and every obligation is kept.
const MAX_LATTICE_REDUCE_BINDINGS: usize = 64;

/// Whether `tr_did` is an elaborated kernel/ABI or Rust sizing supertrait
/// (`Sized`, `MetaSized`, `PointeeSized`, `Gate`, `Sealed`, `Intro`, `Elim`,
/// `Expr`, `HasEval`, `Normalizes`, `InferType`, or any of the 26 global
/// `Dtt::*` marker traits) that should be omitted from surface hole bounds.
pub(crate) fn is_internal_supertrait(tcx: TyCtxt<'_>, prog: &Program<'_>, tr_did: DefId) -> bool {
    let k = &prog.kernel;
    Some(tr_did) == tcx.lang_items().sized_trait()
        || Some(tr_did) == tcx.lang_items().meta_sized_trait()
        || Some(tr_did) == tcx.lang_items().pointee_sized_trait()
        || tr_did == k.expr_trait
        || tr_did == k.has_eval_trait
        || tr_did == k.normal_form_trait
        || tr_did == k.infer_type
        || tr_did == k.dtt_can_compute
        || tr_did == k.dtt_intro
        || tr_did == k.dtt_elim
        || tr_did == k.dtt_small_elim
        || tr_did == k.dtt_large_elim
        || tr_did == k.dtt_canonical
        || tr_did == k.dtt_term
        || tr_did == k.dtt_value
        || tr_did == k.dtt_motive
        || tr_did == k.dtt_small_motive
        || tr_did == k.dtt_large_motive
        || tr_did == k.dtt_matcher
        || tr_did == k.dtt_small_matcher
        || tr_did == k.dtt_large_matcher
        || tr_did == k.dtt_larger_type
        || tr_did == k.dtt_large_infer
        || tr_did == k.dtt_interface
        || tr_did == k.dtt_pi_interface
        || tr_did == k.dtt_pi_arg
        || tr_did == k.dtt_pi_apply_where
        || tr_did == k.dtt_compute_block
        || tr_did == k.dtt_compute_block_layer
        || tr_did == k.dtt_match_input
        || tr_did == k.dtt_arm_check
        || tr_did == k.dtt_return_check
        || tr_did == k.dtt_below_motive_family
        || tr_did == k.dtt_brec_step
        || prog.gate_to_domain.contains_key(&tr_did)
        || prog.intro_to_domain.contains_key(&tr_did)
        || prog.elim_to_domain.contains_key(&tr_did)
        || prog.motive_to_domain.contains_key(&tr_did)
        || prog.matcher_to_domain.contains_key(&tr_did)
        || prog.larger_type_to_domain.contains_key(&tr_did)
        || prog.large_infer_to_domain.contains_key(&tr_did)
}

/// Normalize `_match_k::Input` projections inside `ty` while leaving surface
/// types and `ComputeBlock` `let`-binding names intact.
pub(crate) fn normalize_match_input_proj<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Ty<'tcx> {
    if !mentions_match_input_proj(tcx, prog, ty) {
        return ty;
    }
    let norm = compat::normalize_ty(tcx, env, ty).unwrap_or(ty);
    if norm.references_error() { ty } else { norm }
}

/// Whether `ty` mentions an internal `_match_k::Input` projection or a
/// concrete constructor index projection (`<Ctor<...> as Dom::Intro>::Idx`)
/// that reduces immediately to its canonical index value.
fn mentions_match_input_proj<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
) -> bool {
    if let Some((assoc_did, self_ty)) = compat::as_projection(ty) {
        let tr = tcx.parent(assoc_did);
        if prog.match_input_to_match.contains_key(&tr) {
            return true;
        }
        if prog.intro_to_domain.contains_key(&tr) {
            if let TyKind::Adt(adt, _) = self_ty.kind() {
                if prog.ctor_to_zenum.contains_key(&adt.did()) {
                    return true;
                }
            }
        }
    }
    match ty.kind() {
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => args
            .types()
            .any(|child| mentions_match_input_proj(tcx, prog, child)),
        TyKind::Tuple(tys) => tys
            .iter()
            .any(|child| mentions_match_input_proj(tcx, prog, child)),
        _ => false,
    }
}

/// Extract and meet-semilattice-reduce direct obligations on `target_ty` from
/// a list of `clauses`.
pub(crate) fn extract_direct_from_clauses<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ambient_env: ParamEnv<'tcx>,
    target_ty: Ty<'tcx>,
    clauses: &[ty::Clause<'tcx>],
) -> Vec<DirectObligation<'tcx>> {
    let mut raw_traits: Vec<(ty::TraitRef<'tcx>, Option<DomainId>)> = Vec::new();
    let mut raw_projs: Vec<(DefId, DefId, Symbol, Ty<'tcx>, bool)> = Vec::new();
    let mut raw_outlives: Vec<ty::Region<'tcx>> = Vec::new();

    for clause in clauses {
        match clause.kind().skip_binder() {
            ty::ClauseKind::Trait(tp) => {
                let tr_did = tp.def_id();
                if tr_did == prog.kernel.is_def_eq {
                    if let Some((assoc_did, proj_self)) = compat::as_projection(tp.self_ty()) {
                        let unwrapped_self = match compat::as_projection(proj_self) {
                            Some((nf_did, inner)) if nf_did == prog.kernel.nf_assoc => inner,
                            _ => proj_self,
                        };
                        if unwrapped_self == target_ty {
                            if let Some(rhs_ty) = tp.trait_ref.args.types().nth(1) {
                                let is_tautology = compat::as_projection(rhs_ty).is_some_and(
                                    |(ra, rs)| {
                                        ra == assoc_did
                                            && match compat::as_projection(rs) {
                                                Some((nf_did, inner))
                                                    if nf_did == prog.kernel.nf_assoc =>
                                                {
                                                    inner == target_ty
                                                }
                                                _ => rs == target_ty,
                                            }
                                    },
                                );
                                if !is_tautology {
                                    let norm =
                                        normalize_match_input_proj(tcx, prog, ambient_env, rhs_ty);
                                    let proj_trait = tcx.parent(assoc_did);
                                    let assoc_name = tcx.item_name(assoc_did);
                                    raw_projs.push((proj_trait, assoc_did, assoc_name, norm, true));
                                }
                            }
                            continue;
                        }
                    }
                }
                if let Some((nf_did, inner)) = compat::as_projection(tp.self_ty()) {
                    if nf_did == prog.kernel.nf_assoc && inner == target_ty {
                        if let Some(&dom_id) = prog.canonical_to_domain.get(&tr_did) {
                            if let Some(dom) = prog.domain(dom_id) {
                                let val_args = tcx.mk_args_from_iter(
                                    std::iter::once(ty::GenericArg::from(target_ty))
                                        .chain(tp.trait_ref.args.iter().skip(1)),
                                );
                                let val_tr = ty::TraitRef::new_from_args(
                                    tcx,
                                    dom.canonical_trait(),
                                    val_args,
                                );
                                raw_traits.push((val_tr, Some(dom_id)));
                                continue;
                            }
                        }
                    }
                }
                if tp.self_ty() != target_ty {
                    continue;
                }
                if is_internal_supertrait(tcx, prog, tr_did) {
                    continue;
                }
                let domain = prog.domain_judgement_to_domain(tr_did);
                raw_traits.push((tp.trait_ref, domain));
            }
            ty::ClauseKind::Projection(pp) => {
                let unwrapped_self = match compat::as_projection(pp.projection_term.self_ty()) {
                    Some((nf_did, inner)) if nf_did == prog.kernel.nf_assoc => inner,
                    _ => pp.projection_term.self_ty(),
                };
                if unwrapped_self != target_ty {
                    continue;
                }
                let ty::AliasTermKind::ProjectionTy { def_id: assoc_did } = pp.projection_term.kind
                else {
                    continue;
                };
                if assoc_did == prog.kernel.expr_kind_assoc
                    || assoc_did == prog.kernel.nf_assoc
                    || assoc_did == prog.kernel.infer_type_assoc
                    || prog.elim_assoc_to_domain.contains_key(&assoc_did)
                {
                    continue;
                }
                if let Some(term_ty) = pp.term.as_type() {
                    let norm = normalize_match_input_proj(tcx, prog, ambient_env, term_ty);
                    let proj_trait = tcx.parent(assoc_did);
                    let assoc_name = tcx.item_name(assoc_did);
                    raw_projs.push((proj_trait, assoc_did, assoc_name, norm, false));
                }
            }
            ty::ClauseKind::TypeOutlives(to) => {
                if to.0 == target_ty && !to.1.is_erased() && !raw_outlives.contains(&to.1) {
                    raw_outlives.push(to.1);
                }
            }
            _ => {}
        }
    }

    let mut direct: Vec<DirectObligation<'tcx>> = Vec::new();
    for (trait_ref, domain) in raw_traits {
        let mut assoc_eqs: Vec<(DefId, Symbol, Ty<'tcx>, bool)> = Vec::new();
        for &(proj_trait, assoc_did, assoc_name, val_ty, is_def_eq) in &raw_projs {
            let belongs = proj_trait == trait_ref.def_id
                || domain.is_some_and(|dom| is_domain_index_trait(prog, dom, proj_trait));
            if belongs && !assoc_eqs.iter().any(|(d, _, _, _)| *d == assoc_did) {
                assoc_eqs.push((assoc_did, assoc_name, val_ty, is_def_eq));
            }
        }
        merge_direct_trait(&mut direct, trait_ref, domain, assoc_eqs);
    }
    for region in raw_outlives {
        direct.push(DirectObligation::Outlives(region));
    }

    reduce_direct(tcx, prog, ambient_env, target_ty, direct)
}

/// Insert or merge a `DirectObligation::Trait` into `out`, combining ATB
/// `assoc_eqs` when the same `TraitRef` appears more than once.
fn merge_direct_trait<'tcx>(
    out: &mut Vec<DirectObligation<'tcx>>,
    trait_ref: ty::TraitRef<'tcx>,
    domain: Option<DomainId>,
    assoc_eqs: Vec<(DefId, Symbol, Ty<'tcx>, bool)>,
) {
    for existing in out.iter_mut() {
        if let DirectObligation::Trait {
            trait_ref: ex_tr,
            assoc_eqs: ex_eqs,
            ..
        } = existing
        {
            if *ex_tr == trait_ref {
                for eq in assoc_eqs {
                    if !ex_eqs.iter().any(|(d, _, _, _)| *d == eq.0) {
                        ex_eqs.push(eq);
                    }
                }
                return;
            }
        }
    }
    out.push(DirectObligation::Trait {
        trait_ref,
        domain,
        assoc_eqs,
    });
}

/// Whether `proj_trait` carries ATB indices for domain `dom` (`Intro`, `Elim`,
/// or a point judgement trait of `dom`).
fn is_domain_index_trait(prog: &Program<'_>, dom: DomainId, proj_trait: DefId) -> bool {
    prog.intro_to_domain.get(&proj_trait) == Some(&dom)
        || prog.elim_to_domain.get(&proj_trait) == Some(&dom)
        || prog.domain_judgement_to_domain(proj_trait) == Some(dom)
}

/// Convert one [`DirectObligation`] on `target_ty` into its `'tcx` clauses
/// (the trait predicate plus any attached projection or `IsDefEq` ATB clauses).
pub(crate) fn direct_to_clauses<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    target_ty: Ty<'tcx>,
    ob: &DirectObligation<'tcx>,
) -> Vec<ty::Clause<'tcx>> {
    match ob {
        DirectObligation::Trait {
            trait_ref,
            domain,
            assoc_eqs,
        } => {
            let mut clauses = Vec::with_capacity(1 + assoc_eqs.len());
            clauses.push(compat::mk_clause(
                tcx,
                ty::ClauseKind::Trait(ty::TraitPredicate {
                    trait_ref: *trait_ref,
                    polarity: ty::PredicatePolarity::Positive,
                }),
            ));
            for &(assoc_did, _, val_ty, is_def_eq) in assoc_eqs {
                let proj_trait = tcx.parent(assoc_did);
                let proj_args = if proj_trait == trait_ref.def_id
                    || domain.is_some_and(|dom| is_domain_index_trait(prog, dom, proj_trait))
                {
                    trait_ref.args
                } else {
                    tcx.mk_args(&[ty::GenericArg::from(target_ty)])
                };
                if is_def_eq {
                    let proj_ty = Ty::new_projection_from_args(
                        tcx,
                        ty::IsRigid::No,
                        assoc_did,
                        proj_args,
                    );
                    let defeq_tr = ty::TraitRef::new(tcx, prog.kernel.is_def_eq, [proj_ty, val_ty]);
                    clauses.push(compat::mk_clause(
                        tcx,
                        ty::ClauseKind::Trait(ty::TraitPredicate {
                            trait_ref: defeq_tr,
                            polarity: ty::PredicatePolarity::Positive,
                        }),
                    ));
                } else {
                    let proj_term = ty::AliasTerm::new_from_args(
                        tcx,
                        ty::AliasTermKind::ProjectionTy { def_id: assoc_did },
                        proj_args,
                    );
                    clauses.push(compat::mk_clause(
                        tcx,
                        ty::ClauseKind::Projection(ty::ProjectionPredicate {
                            projection_term: proj_term,
                            term: Term::from(val_ty),
                        }),
                    ));
                }
            }
            clauses
        }
        DirectObligation::Outlives(region) => {
            vec![compat::mk_type_outlives_clause(tcx, target_ty, *region)]
        }
    }
}

/// Reduce `direct` to the maximal elements of the trait-implication
/// meet-semilattice under `ambient_env`.
///
/// Above [`MAX_LATTICE_REDUCE_BINDINGS`] obligations the pairwise entailment
/// matrix would be quadratic in the number of direct obligations, so the
/// semilattice reduction is skipped entirely and every obligation is kept.
pub(crate) fn reduce_direct<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ambient_env: ParamEnv<'tcx>,
    target_ty: Ty<'tcx>,
    direct: Vec<DirectObligation<'tcx>>,
) -> Vec<DirectObligation<'tcx>> {
    if direct.len() <= 1 {
        return direct;
    }

    let mut trait_obs: Vec<DirectObligation<'tcx>> = Vec::new();
    let mut outlives_obs: Vec<DirectObligation<'tcx>> = Vec::new();
    for ob in direct {
        match ob {
            DirectObligation::Trait {
                trait_ref,
                domain,
                assoc_eqs,
            } => merge_direct_trait(&mut trait_obs, trait_ref, domain, assoc_eqs),
            DirectObligation::Outlives(_) => {
                if !outlives_obs.contains(&ob) {
                    outlives_obs.push(ob);
                }
            }
        }
    }

    let n = trait_obs.len();
    if n <= 1 {
        trait_obs.extend(outlives_obs);
        return trait_obs;
    }
    if n > MAX_LATTICE_REDUCE_BINDINGS {
        trait_obs.extend(outlives_obs);
        return trait_obs;
    }

    let clauses_per: Vec<Vec<ty::Clause<'tcx>>> = trait_obs
        .iter()
        .map(|ob| direct_to_clauses(tcx, prog, target_ty, ob))
        .collect();
    let envs_per: Vec<ParamEnv<'tcx>> = clauses_per
        .iter()
        .map(|cs| {
            compat::elaborated_param_env(
                tcx,
                ambient_env
                    .caller_bounds()
                    .iter()
                    .chain(cs.iter().copied()),
            )
        })
        .collect();

    let mut entails = vec![vec![false; n]; n];
    for i in 0..n {
        for j in 0..n {
            if i == j {
                entails[i][j] = true;
                continue;
            }
            entails[i][j] = clauses_per[j]
                .iter()
                .all(|&c| compat::predicate_must_hold(tcx, envs_per[i], c.as_predicate()));
        }
    }

    let mut kept = Vec::with_capacity(n + outlives_obs.len());
    for j in 0..n {
        let dominated = (0..n).any(|i| {
            if i == j || !entails[i][j] {
                return false;
            }
            if !entails[j][i] {
                return true;
            }
            prefer_over(&trait_obs[i], &trait_obs[j], i, j)
        });
        if !dominated {
            kept.push(trait_obs[j].clone());
        }
    }
    kept.sort_by_key(|ob| match ob {
        DirectObligation::Trait { domain, .. } => if domain.is_some() { 0u8 } else { 1u8 },
        DirectObligation::Outlives(_) => 2u8,
    });
    kept.extend(outlives_obs);
    kept
}

/// Tie-breaker when two distinct obligations mutually entail each other:
/// prefer `Dom::{Value, Canonical, Term}` over non-domain traits (like
/// `OfType`), then prefer more attached ATB equalities, then earlier
/// declaration order.
fn prefer_over(a: &DirectObligation<'_>, b: &DirectObligation<'_>, ia: usize, ib: usize) -> bool {
    let rank = |ob: &DirectObligation<'_>| match ob {
        DirectObligation::Trait {
            domain, assoc_eqs, ..
        } => (domain.is_some(), assoc_eqs.len()),
        DirectObligation::Outlives(_) => (false, 0),
    };
    let ra = rank(a);
    let rb = rank(b);
    if ra != rb { ra > rb } else { ia < ib }
}
