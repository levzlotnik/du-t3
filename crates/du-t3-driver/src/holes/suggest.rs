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

use super::{DirectObligation, HoleBinding, HoleGoal, HoleSuggestions, lattice};

/// Compute solver-validated [`HoleSuggestions`] purely in the `'tcx` domain.
pub(crate) fn compute_suggestions<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_struct: DefId,
    context: &[HoleBinding<'tcx>],
    goal: &HoleGoal<'tcx>,
) -> HoleSuggestions<'tcx> {
    if goal.direct.is_empty() {
        return HoleSuggestions::default();
    }

    let hole_preds: Vec<ty::Clause<'tcx>> = compat::explicit_predicates_of(tcx, hole_struct)
        .into_iter()
        .map(|(c, _)| c)
        .collect();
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
        if binding_satisfies_direct(tcx, prog, hole_env, hole_struct, &name_to_hole_param, *ty, &goal.direct) {
            in_scope.push((*name, *ty));
        }
    }

    let mut ctors = Vec::new();
    let mut zstructs = Vec::new();
    let mut attachments = Vec::new();
    let mut target_domains: Vec<DomainId> = Vec::new();

    for ob in &goal.direct {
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
                        if ctor_compatible_with_indices(tcx, ctor.def_id, assoc_eqs)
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

    let functions = matching_functions(tcx, prog, &target_domains);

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
                    .map(|&(d, n, v)| (d, n, v.fold_with(&mut folder)))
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
/// concrete ATB equality in `assoc_eqs` (e.g. `VNil` when `Len = Succ<...>`).
fn ctor_compatible_with_indices<'tcx>(
    tcx: TyCtxt<'tcx>,
    ctor_def: DefId,
    assoc_eqs: &[(DefId, Symbol, Ty<'tcx>)],
) -> bool {
    if assoc_eqs.is_empty() {
        return true;
    }
    let Some(has_elim_impl) = find_ctor_has_elim_impl(tcx, ctor_def) else {
        return true;
    };
    for &(_, idx_name, expected_ty) in assoc_eqs {
        let Some((_, actual_ty, _)) =
            compat::impl_assoc_type(tcx, has_elim_impl, idx_name.as_str())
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

/// Find a constructor's `impl HasElim` `DefId`.
fn find_ctor_has_elim_impl(tcx: TyCtxt<'_>, ctor_def: DefId) -> Option<DefId> {
    let intro_mod = tcx.parent(ctor_def);
    let dom_mod = tcx.parent(intro_mod);
    let (elim_mod, _) = compat::find_child(tcx, dom_mod, "elim")?;
    let (has_elim_tr, _) = compat::find_child(tcx, elim_mod, "HasElim")?;
    for impl_did in tcx.all_impls(has_elim_tr) {
        let self_ty = compat::impl_trait_ref(tcx, impl_did).self_ty();
        if matches!(self_ty.kind(), TyKind::Adt(adt, _) if adt.did() == ctor_def) {
            return Some(impl_did);
        }
    }
    None
}

/// Find callable `zfn`s in `prog` whose `CanCall::Out` return bound targets
/// any domain in `target_domains` (local functions first, then upstream).
fn matching_functions<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    target_domains: &[DomainId],
) -> Vec<ZfnId> {
    if target_domains.is_empty() {
        return Vec::new();
    }
    let mut local_matches = Vec::new();
    let mut upstream_matches = Vec::new();

    for (&zid, zfn) in &prog.zfns {
        let Some(out_assoc) = zfn.out_assoc else {
            continue;
        };
        let Some(cc_trait) = zfn.can_call else {
            continue;
        };
        let id_args = ty::GenericArgs::identity_for_item(tcx, cc_trait);
        let bounds = compat::item_bounds(tcx, out_assoc, id_args);
        let matches = bounds.iter().any(|c| {
            let ty::ClauseKind::Trait(tp) = c.kind().skip_binder() else {
                return false;
            };
            prog.as_trait_to_domain
                .get(&tp.def_id())
                .is_some_and(|dom| target_domains.contains(dom))
        });
        if matches {
            if zfn.is_local {
                local_matches.push(zid);
            } else {
                upstream_matches.push(zid);
            }
        }
    }
    local_matches.sort_by_key(|id| compat::clean_def_path(tcx, id.0));
    upstream_matches.sort_by_key(|id| compat::clean_def_path(tcx, id.0));
    local_matches.extend(upstream_matches);
    local_matches
}

/// Format a `zenum` constructor template like `TNat::Zero` or `TNat::Succ<?_>`
/// for [`super::view`].
pub(crate) fn ctor_template(tcx: TyCtxt<'_>, prog: &Program<'_>, zid: ZenumId, idx: usize) -> Option<String> {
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

/// Format a callable `zfn` template like `Mul::Call<?n, ?m>` for [`super::view`].
pub(crate) fn fn_template(tcx: TyCtxt<'_>, prog: &Program<'_>, zid: ZfnId) -> Option<String> {
    let zfn = prog.zfns.get(&zid)?;
    let path = compat::clean_def_path(tcx, zid.0);
    let alias = zfn.call_alias?;
    let gens = tcx.generics_of(alias);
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
        Some(format!("{path}::Call"))
    } else {
        Some(format!("{path}::Call<{}>", placeholders.join(", ")))
    }
}

/// Suppress unused import warnings when only `GenericArgKind` is needed elsewhere.
const _: Option<GenericArgKind<'static>> = None;
