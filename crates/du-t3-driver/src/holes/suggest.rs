//! Deep-embedded fill suggestions derived from `HoleBinding`, `HoleGoal`, and
//! `Program<'tcx>` using `rustc`'s own trait solver.

use std::collections::HashMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    self, GenericArgKind, Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable,
};
use rustc_span::Symbol;

use crate::compat;
use crate::program::{DomainId, Program, ZenumId, ZfnId};

use super::{DirectObligation, HoleBinding, HoleGoal, HoleSite, HoleSuggestions, lattice};

/// Compute solver-validated [`HoleSuggestions`] purely in the `'tcx` domain.
pub(crate) fn compute_suggestions<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_struct: DefId,
    site: Option<&HoleSite<'tcx>>,
    context: &[HoleBinding<'tcx>],
    context_preds: &[ty::Clause<'tcx>],
    goal: &HoleGoal<'tcx>,
) -> HoleSuggestions<'tcx> {
    if goal.direct.is_empty() {
        return HoleSuggestions::default();
    }

    let mut hole_preds: Vec<ty::Clause<'tcx>> = context_preds.to_vec();
    if let Some(HoleSite::LetRhs { block_id, .. } | HoleSite::BlockTail { block_id, .. }) = site {
        if let Some(blk) = prog.blocks.get(block_id) {
            let mut promoted = Vec::new();
            for clause in &hole_preds {
                let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                    continue;
                };
                let TyKind::Param(p) = tp.self_ty().kind() else {
                    continue;
                };
                if !blk.let_names.contains(&p.name) {
                    continue;
                }
                if let Some(&dom_id) = prog.term_to_domain.get(&tp.def_id()) {
                    if let Some(dom) = prog.domain(dom_id) {
                        let val_tr =
                            ty::TraitRef::new_from_args(tcx, dom.value_trait(), tp.trait_ref.args);
                        promoted.push(compat::mk_clause(
                            tcx,
                            ty::ClauseKind::Trait(ty::TraitPredicate {
                                trait_ref: val_tr,
                                polarity: ty::PredicatePolarity::Positive,
                            }),
                        ));
                    }
                }
            }
            hole_preds.extend(promoted);
        }
    }
    let hole_env = compat::elaborated_param_env(tcx, hole_preds);

    let mut name_to_hole_param: HashMap<Symbol, Ty<'tcx>> = HashMap::new();
    let gens = tcx.generics_of(hole_struct);
    for param in &gens.own_params {
        if matches!(param.kind, ty::GenericParamDefKind::Type { .. }) {
            name_to_hole_param.insert(param.name, Ty::new_param(tcx, param.index, param.name));
        }
    }

    let mut in_scope = Vec::new();
    for binding in context {
        let HoleBinding::Type { name, ty, .. } = binding else {
            continue;
        };
        if binding_satisfies_direct(
            tcx,
            prog,
            hole_env,
            hole_struct,
            &name_to_hole_param,
            *ty,
            &goal.direct,
        ) {
            in_scope.push((*name, *ty));
        }
    }

    let mut ctors = Vec::new();
    let mut zstructs = Vec::new();
    let mut attachments = Vec::new();
    let mut target_domains: Vec<DomainId> = Vec::new();
    let mut wants_of_type = false;

    for ob in &goal.direct {
        let DirectObligation::Trait { trait_ref, .. } = ob else {
            continue;
        };
        if trait_ref.def_id == prog.kernel.of_type {
            wants_of_type = true;
        }
        let DirectObligation::Trait {
            domain: Some(dom_id),
            assoc_eqs,
            ..
        } = ob
        else {
            continue;
        };
        if !target_domains.contains(dom_id) {
            target_domains.push(*dom_id);
        }
        match *dom_id {
            DomainId::Zenum(zid) => {
                if let Some(z) = prog.zenums.get(&zid) {
                    for (idx, ctor) in z.ctors.iter().enumerate() {
                        if ctor_compatible_with_indices(tcx, ctor.intro_impl, assoc_eqs)
                            && !ctors.contains(&(zid, idx))
                        {
                            ctors.push((zid, idx));
                        }
                    }
                }
            }
            DomainId::Zstruct(sid) => {
                if !zstructs.contains(&sid) {
                    zstructs.push(sid);
                }
            }
            DomainId::DeclZfn(did) => {
                if let Some(atts) = prog.attachments_by_sig.get(&did) {
                    for &aid in atts {
                        if !attachments.contains(&aid) {
                            attachments.push(aid);
                        }
                    }
                }
            }
        }
    }

    let mut functions = matching_functions(tcx, prog, &target_domains);
    if wants_of_type {
        functions.extend(matching_of_type_functions(tcx, prog));
        functions.sort_by_key(|&id| {
            let local = prog.zfns.get(&id).is_some_and(|z| z.is_local);
            (
                !local,
                compat::clean_def_path(tcx, prog.zfn_display_def_id(id)),
            )
        });
        functions.dedup();
    }

    HoleSuggestions {
        in_scope,
        ctors,
        zstructs,
        attachments,
        functions,
    }
}

/// Test whether context parameter `candidate_ty` satisfies every obligation in
/// `direct` under `hole_env` (remapping impl-local params by name into
/// `hole_struct`'s parameter space).
fn binding_satisfies_direct<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_env: ty::ParamEnv<'tcx>,
    hole_struct: DefId,
    name_to_hole_param: &HashMap<Symbol, Ty<'tcx>>,
    candidate_ty: Ty<'tcx>,
    direct: &[DirectObligation<'tcx>],
) -> bool {
    let mut folder = RemapHoleAndParams {
        tcx,
        hole_struct,
        candidate_ty,
        name_to_hole_param,
    };
    for ob in direct {
        let remapped = match ob {
            DirectObligation::Trait {
                trait_ref,
                domain,
                assoc_eqs,
            } => DirectObligation::Trait {
                trait_ref: trait_ref.fold_with(&mut folder),
                domain: *domain,
                assoc_eqs: assoc_eqs
                    .iter()
                    .map(|&(d, n, v, eq)| (d, n, v.fold_with(&mut folder), eq))
                    .collect(),
            },
            DirectObligation::Outlives(r) => DirectObligation::Outlives(*r),
        };
        let clauses = lattice::direct_to_clauses(tcx, prog, candidate_ty, &remapped);
        if !clauses
            .into_iter()
            .all(|c| compat::predicate_must_hold(tcx, hole_env, c.as_predicate()))
        {
            return false;
        }
    }
    true
}

/// Folder replacing `Hole<...>` with `candidate_ty` and aligning impl `Param`s
/// by name into `hole_struct`'s generic parameter space.
struct RemapHoleAndParams<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    hole_struct: DefId,
    candidate_ty: Ty<'tcx>,
    name_to_hole_param: &'a HashMap<Symbol, Ty<'tcx>>,
}

impl<'a, 'tcx> TypeFolder<TyCtxt<'tcx>> for RemapHoleAndParams<'a, 'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn fold_ty(&mut self, ty: Ty<'tcx>) -> Ty<'tcx> {
        match ty.kind() {
            TyKind::Adt(adt, _) if adt.did() == self.hole_struct => self.candidate_ty,
            TyKind::Param(p) => self
                .name_to_hole_param
                .get(&p.name)
                .copied()
                .unwrap_or(ty),
            _ => ty.super_fold_with(self),
        }
    }
}

/// Filter out constructors whose concrete return index head contradicts a
/// concrete ATB constraint in `assoc_eqs` (e.g. `VNil` when `N = Succ<...>`).
fn ctor_compatible_with_indices<'tcx>(
    tcx: TyCtxt<'tcx>,
    intro_impl: Option<DefId>,
    assoc_eqs: &[(DefId, Symbol, Ty<'tcx>, bool)],
) -> bool {
    if assoc_eqs.is_empty() {
        return true;
    }
    let Some(intro_impl) = intro_impl else {
        return true;
    };
    for &(assoc_did, _, expected_ty, _) in assoc_eqs {
        let Some((_, actual_ty, _)) = compat::impl_assoc_type_by_def(tcx, intro_impl, assoc_did)
        else {
            continue;
        };
        if let (TyKind::Adt(a1, _), TyKind::Adt(a2, _)) = (actual_ty.kind(), expected_ty.kind()) {
            if a1.did() != a2.did() {
                return false;
            }
        }
    }
    true
}

/// Find callable `zfn`s in `prog` whose `InferType::Type` targets any domain
/// in `target_domains` (local functions first, then upstream).
fn matching_functions<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    target_domains: &[DomainId],
) -> Vec<ZfnId> {
    if target_domains.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for dom in target_domains {
        if let Some(ids) = prog.zfns_by_return_domain.get(dom) {
            matches.extend(ids.iter().copied());
        }
    }
    matches.sort_by_key(|&id| {
        let local = prog.zfns.get(&id).is_some_and(|z| z.is_local);
        (
            !local,
            compat::clean_def_path(tcx, prog.zfn_display_def_id(id)),
        )
    });
    matches.dedup();
    matches
}

/// Find callable `zfn`s returning `OfType<...>` for a generic type parameter
/// (such as `TVec::Head`, `TVec::Tail`, and `TVec::Index`), ordered local-first
/// then by clean path.
fn matching_of_type_functions<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> Vec<ZfnId> {
    let mut matches: Vec<ZfnId> = prog
        .zfns
        .values()
        .filter(|zfn| zfn.type_impl.is_none())
        .filter(|zfn| {
            let Some(infer_impl) = zfn.infer_impl else {
                return false;
            };
            let Some((_, ret_ty, _)) = compat::impl_assoc_type_by_def(
                tcx,
                infer_impl,
                prog.kernel.infer_type_assoc,
            ) else {
                return false;
            };
            matches!(ret_ty.kind(), TyKind::Param(_))
        })
        .map(|zfn| zfn.id)
        .collect();
    matches.sort_by_key(|&id| {
        let local = prog.zfns.get(&id).is_some_and(|z| z.is_local);
        (
            !local,
            compat::clean_def_path(tcx, prog.zfn_display_def_id(id)),
        )
    });
    matches.dedup();
    matches
}

/// Format a `zenum` constructor template like `TNat::Zero` or `TNat::Succ<?_>`
/// for [`super::view`].
pub(crate) fn ctor_template(
    tcx: TyCtxt<'_>,
    prog: &Program<'_>,
    zid: ZenumId,
    idx: usize,
) -> Option<String> {
    let z = prog.zenums.get(&zid)?;
    let ctor = z.ctors.get(idx)?;
    let path = compat::clean_def_path(tcx, ctor.def_id);
    let gens = tcx.generics_of(ctor.def_id);
    let mut placeholders = Vec::new();
    for param in &gens.own_params {
        if matches!(param.kind, ty::GenericParamDefKind::Type { .. }) {
            placeholders.push(format!("?{}", param.name.as_str().to_ascii_lowercase()));
        }
    }
    if placeholders.is_empty() {
        Some(path)
    } else {
        Some(format!("{path}<{}>", placeholders.join(", ")))
    }
}

/// Format a callable `zfn` template like `Mul<?n, ?m>` for [`super::view`].
pub(crate) fn fn_template(tcx: TyCtxt<'_>, prog: &Program<'_>, zid: ZfnId) -> Option<String> {
    let zfn = prog.zfns.get(&zid)?;
    let app = zfn.app_struct?;
    let path = compat::clean_def_path(tcx, zfn.display_def_id());
    let gens = tcx.generics_of(app);
    let mut placeholders = Vec::new();
    for param in &gens.own_params {
        if matches!(param.kind, ty::GenericParamDefKind::Type { .. }) {
            let clean = if param.name.as_str() == "__Self" {
                "self".to_string()
            } else {
                param.name.as_str().to_ascii_lowercase()
            };
            placeholders.push(format!("?{clean}"));
        }
    }
    if placeholders.is_empty() {
        Some(path)
    } else {
        Some(format!("{path}<{}>", placeholders.join(", ")))
    }
}

/// Suppress unused import warnings when only `GenericArgKind` is needed elsewhere.
const _: Option<GenericArgKind<'static>> = None;
