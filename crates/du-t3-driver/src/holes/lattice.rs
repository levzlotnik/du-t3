//! Meet-semilattice maximal-element reduction for [`DirectObligation`].
//!
//! Uses `rustc`'s own supertrait elaboration and trait solver
//! (`compat::elaborated_param_env` + `compat::predicate_must_hold`) so that
//! any strictly weaker supertrait (such as `TypeCheck<TNat::AsType>` under
//! `TNat::AsTrait`) collapses automatically, while incomparable bounds (such
//! as `TNat::AsTrait` + `MyUserspaceTrait`) both remain maximal.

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
/// (`Sized`, `MetaSized`, `PointeeSized`, `Gate`, `Sealed`, `HasElim`, `Expr`,
/// `Eval`, `InferType`, or any of the 10 global `Dtt::*` marker traits) that
/// should be omitted from surface hole bounds.
pub(crate) fn is_internal_supertrait(tcx: TyCtxt<'_>, prog: &Program<'_>, tr_did: DefId) -> bool {
    let k = &prog.kernel;
    Some(tr_did) == tcx.lang_items().sized_trait()
        || Some(tr_did) == tcx.lang_items().meta_sized_trait()
        || Some(tr_did) == tcx.lang_items().pointee_sized_trait()
        || tr_did == k.expr_trait
        || tr_did == k.eval_trait
        || tr_did == k.infer_type
        || tr_did == k.dtt_as_trait
        || tr_did == k.dtt_motive
        || tr_did == k.dtt_matcher
        || tr_did == k.dtt_has_elim
        || tr_did == k.dtt_interface
        || tr_did == k.dtt_can_call
        || tr_did == k.dtt_compute_block
        || tr_did == k.dtt_match_input
        || tr_did == k.dtt_arm_check
        || tr_did == k.dtt_return_check
        || prog.gate_to_domain.contains_key(&tr_did)
        || prog.has_elim_to_domain.contains_key(&tr_did)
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
    let norm = compat::normalize_ty(tcx, env, ty);
    if norm.references_error() { ty } else { norm }
}

/// Whether `ty` mentions an internal `_match_k::Input` projection.
fn mentions_match_input_proj<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
) -> bool {
    if let Some((assoc_did, _)) = compat::as_projection(ty) {
        let tr = tcx.parent(assoc_did);
        let parent_mod = tcx.parent(tr);
        if prog
            .matches
            .get(&crate::program::MatchId(parent_mod))
            .is_some_and(|m| m.input_trait == Some(tr))
        {
            return true;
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
    let mut raw_projs: Vec<(DefId, DefId, Symbol, Ty<'tcx>)> = Vec::new();
    let mut raw_outlives: Vec<ty::Region<'tcx>> = Vec::new();

    for clause in clauses {
        match clause.kind().skip_binder() {
            ty::ClauseKind::Trait(tp) => {
                if tp.self_ty() != target_ty {
                    continue;
                }
                let tr_did = tp.def_id();
                if is_internal_supertrait(tcx, prog, tr_did) {
                    continue;
                }
                let domain = prog.as_trait_to_domain.get(&tr_did).copied();
                raw_traits.push((tp.trait_ref, domain));
            }
            ty::ClauseKind::Projection(pp) => {
                if pp.projection_term.self_ty() != target_ty {
                    continue;
                }
                let ty::AliasTermKind::ProjectionTy { def_id: assoc_did } = pp.projection_term.kind
                else {
                    continue;
                };
                let assoc_name = tcx.item_name(assoc_did);
                if matches!(
                    assoc_name.as_str(),
                    "__DttExprKind" | "__DttEvalOut" | "Type" | "Elim"
                ) {
                    continue;
                }
                if let Some(term_ty) = pp.term.as_type() {
                    let norm = normalize_match_input_proj(tcx, prog, ambient_env, term_ty);
                    let proj_trait = tcx.parent(assoc_did);
                    raw_projs.push((proj_trait, assoc_did, assoc_name, norm));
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
        let mut assoc_eqs: Vec<(DefId, Symbol, Ty<'tcx>)> = Vec::new();
        for &(proj_trait, assoc_did, assoc_name, val_ty) in &raw_projs {
            let belongs = proj_trait == trait_ref.def_id
                || domain.is_some_and(|dom| is_domain_has_elim(tcx, prog, dom, proj_trait));
            if belongs && !assoc_eqs.iter().any(|(d, _, _)| *d == assoc_did) {
                assoc_eqs.push((assoc_did, assoc_name, val_ty));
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
    assoc_eqs: Vec<(DefId, Symbol, Ty<'tcx>)>,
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
                    if !ex_eqs.iter().any(|(d, _, _)| *d == eq.0) {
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

/// Whether `proj_trait` is `Dom::elim::HasElim` for domain `dom`.
fn is_domain_has_elim(
    _tcx: TyCtxt<'_>,
    prog: &Program<'_>,
    dom: DomainId,
    proj_trait: DefId,
) -> bool {
    prog.has_elim_to_domain.get(&proj_trait) == Some(&dom)
}

/// Convert one [`DirectObligation`] on `target_ty` into its `'tcx` clauses
/// (the trait predicate plus any attached projection equality clauses).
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
            for &(assoc_did, _, val_ty) in assoc_eqs {
                let proj_trait = tcx.parent(assoc_did);
                let proj_args = if proj_trait == trait_ref.def_id
                    || domain.is_some_and(|dom| is_domain_has_elim(tcx, prog, dom, proj_trait))
                {
                    trait_ref.args
                } else {
                    tcx.mk_args(&[ty::GenericArg::from(target_ty)])
                };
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
/// prefer `Dom::AsTrait` over non-domain traits (like `TypeCheck`), then
/// prefer more attached ATB equalities, then earlier declaration order.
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
