//! Expression-scrutinee discovery for local `_match_k` modules, scanning each
//! local `zfn` tree's impl `where`-clauses and RHS types for
//! `<Eval<Scrut> as Elim>::Rec<Matcher<...>>`.

use std::collections::HashMap;

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, Ty, TyCtxt};

use crate::compat;

use super::super::{
    BlockDef, BlockId, KernelDefs, MatchDef, MatchId, StructLitDef, StructLitId, ZfnBody, ZfnDef,
    ZfnId,
};
use super::match_detect;

/// Discover `MatchScrut::Expr` scrutinee types by scanning each local `zfn`
/// tree's impl `where`-clauses and RHS types.
#[allow(clippy::too_many_arguments)]
pub(super) fn discover_expr_scrutinees<'tcx>(
    tcx: TyCtxt<'tcx>,
    kernel: &KernelDefs,
    elim_assoc_to_domain: &HashMap<DefId, super::DomainId>,
    large_unwrap_to_domain: &HashMap<DefId, super::DomainId>,
    brec_matcher_to_zenum: &HashMap<DefId, super::ZenumId>,
    step_alias_to_zfn: &HashMap<DefId, ZfnId>,
    matcher_struct_to_match: &HashMap<DefId, MatchId>,
    zfns: &HashMap<ZfnId, ZfnDef>,
    matches: &HashMap<MatchId, MatchDef<'tcx>>,
    blocks: &HashMap<BlockId, BlockDef<'tcx>>,
    struct_lits: &HashMap<StructLitId, StructLitDef<'tcx>>,
) -> HashMap<MatchId, Ty<'tcx>> {
    let mut found = HashMap::new();
    for zfn in zfns.values() {
        if !zfn.is_local {
            continue;
        }
        let mut impls: Vec<LocalDefId> = Vec::new();
        match zfn.body {
            ZfnBody::Direct { eval_impl, .. } | ZfnBody::Match { eval_impl, .. } => {
                if let Some(im) = eval_impl {
                    impls.push(im);
                }
            }
        }
        if let Some(local_mod) = zfn.id.0.as_local() {
            for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                if tcx.impl_is_of_trait(impl_local) && !impls.contains(&impl_local) {
                    impls.push(impl_local);
                }
            }
        }
        for &mid in &zfn.matches {
            if let Some(m) = matches.get(&mid) {
                impls.extend(m.arms.iter().filter_map(|arm| arm.eval_impl));
                impls.extend(m.arms.iter().filter_map(|arm| arm.large_infer_impl));
            }
            if let Some(local_mod) = mid.0.as_local() {
                for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                    if tcx.impl_is_of_trait(impl_local) && !impls.contains(&impl_local) {
                        impls.push(impl_local);
                    }
                }
            }
        }
        for &bid in &zfn.blocks {
            if let Some(b) = blocks.get(&bid) {
                impls.push(b.impl_def_id);
            }
            if let Some(local_mod) = bid.0.as_local() {
                for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
                    if tcx.impl_is_of_trait(impl_local) && !impls.contains(&impl_local) {
                        impls.push(impl_local);
                    }
                }
            }
        }
        for &sid in &zfn.struct_lits {
            if let Some(s) = struct_lits.get(&sid) {
                impls.push(s.impl_def_id);
            }
        }
        for impl_local in impls {
            for (clause, _) in compat::explicit_predicates_of(tcx, impl_local.to_def_id()) {
                let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                    continue;
                };
                if let Some(parent_mod) = tcx.opt_parent(tp.def_id()) {
                    let candidate_mid = MatchId(parent_mod);
                    if let Some(m) = matches.get(&candidate_mid) {
                        if let super::super::MatchScrut::Expr { slot, .. } = m.scrut {
                            let non_self_args =
                                compat::term_args(&tp.trait_ref.args.as_slice()[1..]);
                            if let Some(arg_ty) = non_self_args.get(slot).and_then(|a| a.as_type())
                            {
                                let scrut_ty = match_detect::unwrap_nf(kernel, arg_ty);
                                found.entry(candidate_mid).or_insert(scrut_ty);
                            }
                        }
                    }
                }
                let unwrapped = match_detect::unwrap_elim_projection(
                    tcx,
                    kernel,
                    large_unwrap_to_domain,
                    step_alias_to_zfn,
                    tp.self_ty(),
                );
                if let Some((mid, scrut_ty)) = match_detect::extract_elim_matcher(
                    kernel,
                    elim_assoc_to_domain,
                    brec_matcher_to_zenum,
                    matcher_struct_to_match,
                    unwrapped,
                ) {
                    found.entry(mid).or_insert(scrut_ty);
                }
            }
        }
    }
    found
}
