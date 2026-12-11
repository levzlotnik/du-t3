//! Phase 2A — Named typed holes (`?name`).
//!
//! Extracts each local hole's exact local context (`tcx.generics_of` +
//! `tcx.explicit_predicates_of`) and expected trait obligations directly from
//! `tcx` (`item_bounds` of the enclosing `_ReturnCheck::_Ret`,
//! `ArmCheck::Result`, `ComputeBlock::<Let>` / `__Return`, `Interface::<Field>`,
//! or `predicates_of` of an enclosing callee/constructor parameter slot), emits
//! a structured `DiagKind::TypedHole` diagnostic at `?name`'s exact span, and
//! supplies [`collect_hole_infos`] to the service / MCP / LSP layers.

use std::collections::BTreeMap;

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{
    self, GenericArgKind, GenericArgsRef, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt,
};
use rustc_span::Symbol;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic, HoleContextEntry, HoleInfo};
use crate::pretty;
use crate::program::{DomainId, ExprKind, HoleDef, HoleId, Program, ZfnBody};

/// Extract structured [`HoleInfo`] for every local named typed hole in `prog`.
pub(crate) fn collect_hole_infos<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
) -> BTreeMap<HoleId, HoleInfo> {
    let mut out = BTreeMap::new();
    for &hid in &prog.local_holes {
        if let Some(hole) = prog.holes.get(&hid) {
            out.insert(hid, extract_hole_info(tcx, prog, hole));
        }
    }
    out
}

/// Emit `DiagKind::TypedHole` diagnostics for every local named typed hole.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &hid in &prog.local_holes {
        let Some(hole) = prog.holes.get(&hid) else {
            continue;
        };
        let info = extract_hole_info(tcx, prog, hole);
        let expected_display = if info.expected.is_empty() {
            "<inferred>".to_string()
        } else {
            info.expected.join(" + ")
        };
        let message = format!(
            "[dtt] typed hole `?{}` in `{}` expects `{expected_display}`",
            info.name, info.owner
        );
        let mut notes = Vec::new();
        for entry in &info.context {
            if entry.bounds.is_empty() {
                notes.push(format!("in scope: `{}`", entry.name));
            } else {
                notes.push(format!(
                    "in scope: `{}: {}`",
                    entry.name,
                    entry.bounds.join(" + ")
                ));
            }
        }
        let help = format!("replace `?{}` with a DTT term satisfying `{expected_display}`", info.name);

        let mut err = tcx.dcx().struct_span_err(hole.span, message.clone());
        for note in &notes {
            err.note(note.clone());
        }
        err.help(help.clone());
        err.emit();

        let mut diag_item = DttDiagnostic::error(DiagKind::TypedHole, message)
            .with_span(info.span.clone())
            .with_help(help)
            .with_notes(notes);
        if !info.expected.is_empty() {
            diag_item = diag_item.with_expected(expected_display);
        }
        sink.push(diag_item);
    }
}

/// Build the complete [`HoleInfo`] for one [`HoleDef`].
fn extract_hole_info<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleDef,
) -> HoleInfo {
    let owner = compat::clean_def_path(tcx, hole.owner_fn.0);
    let span = diag::span_info(tcx.sess.source_map(), hole.span);
    let context = extract_hole_context(tcx, prog, hole.hole_struct);
    let expected = find_hole_expected_bounds(tcx, prog, hole);
    HoleInfo {
        name: hole.name.as_str().to_string(),
        owner,
        span,
        expected,
        context,
    }
}

/// Extract ordered local bindings from `tcx.generics_of(hole_struct)` and
/// `compat::explicit_predicates_of(tcx, hole_struct)`.
fn extract_hole_context<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole_struct: DefId,
) -> Vec<HoleContextEntry> {
    let gens = tcx.generics_of(hole_struct);
    let preds: Vec<ty::Clause<'tcx>> = compat::explicit_predicates_of(tcx, hole_struct)
        .into_iter()
        .map(|(c, _)| c)
        .collect();
    let env = compat::explicit_param_env(tcx, hole_struct);
    let mut entries = Vec::with_capacity(gens.own_params.len());

    for param in &gens.own_params {
        match param.kind {
            ty::GenericParamDefKind::Lifetime => {
                let mut bounds = Vec::new();
                for clause in &preds {
                    if let ty::ClauseKind::RegionOutlives(outlives) = clause.kind().skip_binder() {
                        if outlives.0.to_string() == param.name.as_str() {
                            bounds.push(outlives.1.to_string());
                        }
                    }
                }
                entries.push(HoleContextEntry {
                    name: param.name.as_str().to_string(),
                    bounds,
                });
            }
            ty::GenericParamDefKind::Type { .. } => {
                let target_ty = Ty::new_param(tcx, param.index, param.name);
                let bounds = render_bounds_for_target(tcx, prog, env, target_ty, &preds);
                entries.push(HoleContextEntry {
                    name: param.name.as_str().to_string(),
                    bounds,
                });
            }
            ty::GenericParamDefKind::Const { .. } => {
                entries.push(HoleContextEntry {
                    name: param.name.as_str().to_string(),
                    bounds: Vec::new(),
                });
            }
        }
    }
    entries
}

/// Search every RHS expression site inside `hole.owner_fn` for `hole.hole_struct`
/// and return the rendered expected trait bounds at the exact slot where the
/// hole appears.
fn find_hole_expected_bounds<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hole: &HoleDef,
) -> Vec<String> {
    let Some(zfn) = prog.zfns.get(&hole.owner_fn) else {
        return Vec::new();
    };

    let mut sites: Vec<(Ty<'tcx>, Vec<String>, ParamEnv<'tcx>)> = Vec::new();

    if let ZfnBody::Direct {
        return_check_impl: Some(im),
        ..
    } = zfn.body
    {
        let impl_did = im.to_def_id();
        if let Some((_, rhs_ty, _)) = compat::impl_assoc_type(tcx, impl_did, "_Ret") {
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let env = compat::explicit_param_env(tcx, impl_did);
            let bounds = assoc_expected_bounds(tcx, prog, env, impl_tr, "_Ret");
            sites.push((rhs_ty, bounds, env));
        }
    }

    for &mid in &zfn.matches {
        let Some(m) = prog.matches.get(&mid) else {
            continue;
        };
        for arm in &m.arms {
            let Some(im) = arm.arm_check_impl else {
                continue;
            };
            let impl_did = im.to_def_id();
            let Some((_, rhs_ty, _)) = compat::impl_assoc_type(tcx, impl_did, "Result") else {
                continue;
            };
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let env = compat::explicit_param_env(tcx, impl_did);
            let bounds = assoc_expected_bounds(tcx, prog, env, impl_tr, "Result");
            sites.push((rhs_ty, bounds, env));
        }
    }

    for &bid in &zfn.blocks {
        let Some(blk) = prog.blocks.get(&bid) else {
            continue;
        };
        let impl_did = blk.impl_def_id.to_def_id();
        let impl_tr = compat::impl_trait_ref(tcx, impl_did);
        let env = compat::explicit_param_env(tcx, impl_did);
        for &let_name in &blk.let_names {
            if let Some((_, rhs_ty, _)) =
                compat::impl_assoc_type(tcx, impl_did, let_name.as_str())
            {
                let bounds = assoc_expected_bounds(tcx, prog, env, impl_tr, let_name.as_str());
                sites.push((rhs_ty, bounds, env));
            }
        }
        if let Some((_, rhs_ty, _)) = compat::impl_assoc_type(tcx, impl_did, "__Return") {
            let bounds = assoc_expected_bounds(tcx, prog, env, impl_tr, "__Return");
            sites.push((rhs_ty, bounds, env));
        }
    }

    for &sid in &zfn.struct_lits {
        let Some(sl) = prog.struct_lits.get(&sid) else {
            continue;
        };
        let Some(zs) = prog.zstructs.get(&sl.target_dom) else {
            continue;
        };
        let impl_did = sl.impl_def_id.to_def_id();
        let env = compat::explicit_param_env(tcx, impl_did);
        for item in &zs.items {
            if !matches!(item.kind, ty::AssocKind::Type { .. }) {
                continue;
            }
            if let Some((_, rhs_ty, _)) =
                compat::impl_assoc_type(tcx, impl_did, item.name.as_str())
            {
                let bounds =
                    assoc_expected_bounds(tcx, prog, env, sl.iface_trait_ref, item.name.as_str());
                sites.push((rhs_ty, bounds, env));
            }
        }
    }

    for (rhs_ty, outer_bounds, env) in sites {
        if let Some(found) = walk_for_hole(tcx, prog, env, rhs_ty, hole.hole_struct, &outer_bounds)
        {
            return found;
        }
    }
    Vec::new()
}

/// Recursively walk `ty` looking for `hole_struct`, carrying the expected
/// bounds of the current syntactic slot.
fn walk_for_hole<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    ty: Ty<'tcx>,
    hole_struct: DefId,
    slot_bounds: &[String],
) -> Option<Vec<String>> {
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            if adt.did() == hole_struct {
                return Some(slot_bounds.to_vec());
            }
            let bounds_owner = adt_bounds_owner(prog, adt.did());
            for (idx, arg) in args.iter().enumerate() {
                let GenericArgKind::Type(child_ty) = arg.kind() else {
                    continue;
                };
                let child_bounds = param_slot_bounds(tcx, prog, env, bounds_owner, idx, args);
                if let Some(found) =
                    walk_for_hole(tcx, prog, env, child_ty, hole_struct, &child_bounds)
                {
                    return Some(found);
                }
            }
            None
        }
        TyKind::Alias(_, alias) => {
            if let ty::AliasTyKind::Projection { def_id: assoc_did } = alias.kind {
                let assoc_name = tcx.item_name(assoc_did);
                let trait_did = tcx.parent(assoc_did);
                if assoc_name.as_str() == "__DttEvalOut" && trait_did == prog.kernel.eval_trait {
                    return walk_for_hole(
                        tcx,
                        prog,
                        env,
                        alias.self_ty(),
                        hole_struct,
                        slot_bounds,
                    );
                }
                if assoc_name.as_str() == "Out"
                    && tcx
                        .opt_item_name(trait_did)
                        .is_some_and(|n| n.as_str() == "CanCall")
                {
                    for (idx, arg) in alias.args.iter().enumerate().skip(1) {
                        let GenericArgKind::Type(child_ty) = arg.kind() else {
                            continue;
                        };
                        let child_bounds =
                            param_slot_bounds(tcx, prog, env, trait_did, idx, alias.args);
                        if let Some(found) =
                            walk_for_hole(tcx, prog, env, child_ty, hole_struct, &child_bounds)
                        {
                            return Some(found);
                        }
                    }
                    return None;
                }
            }
            for arg in alias.args.iter() {
                if let GenericArgKind::Type(child_ty) = arg.kind() {
                    if let Some(found) = walk_for_hole(tcx, prog, env, child_ty, hole_struct, &[]) {
                        return Some(found);
                    }
                }
            }
            None
        }
        TyKind::Tuple(tys) => {
            for elem in tys.iter() {
                if let Some(found) = walk_for_hole(tcx, prog, env, elem, hole_struct, &[]) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

/// Select the `DefId` whose `predicates_of` carries the declared parameter
/// bounds of an ADT constructor or application (`ZenumCtor` / `ZstructData` /
/// `PiLambda` carry their bounds on their `Dtt::Expr` impl; `App` carries its
/// bounds on the struct itself).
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

/// Extract rendered surface bounds for generic parameter slot `slot_idx` of
/// `owner_did`, instantiated at `args`.
fn param_slot_bounds<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    owner_did: DefId,
    slot_idx: usize,
    args: GenericArgsRef<'tcx>,
) -> Vec<String> {
    let gens = tcx.generics_of(owner_did);
    let Some(param) = gens.own_params.get(slot_idx) else {
        return Vec::new();
    };
    let param_ty = Ty::new_param(tcx, param.index, param.name);
    let target_ty = args
        .get(slot_idx)
        .and_then(|a| a.as_type())
        .unwrap_or(param_ty);
    let clauses: Vec<ty::Clause<'tcx>> = compat::explicit_predicates_of(tcx, owner_did)
        .into_iter()
        .map(|(c, _)| compat::instantiate_clause(tcx, c, args))
        .collect();
    render_bounds_for_target(tcx, prog, env, target_ty, &clauses)
}

/// Extract rendered surface bounds declared on associated type `assoc_name` of
/// `trait_ref`.
fn assoc_expected_bounds<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    trait_ref: ty::TraitRef<'tcx>,
    assoc_name: &str,
) -> Vec<String> {
    let Some((_, assoc_did, _)) = compat::assoc_items(tcx, trait_ref.def_id)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == assoc_name)
    else {
        return Vec::new();
    };
    let clauses = compat::item_bounds(tcx, assoc_did, trait_ref.args);
    let target_ty = Ty::new_projection_from_args(tcx, ty::IsRigid::No, assoc_did, trait_ref.args);
    render_bounds_for_target(tcx, prog, env, target_ty, &clauses)
}

/// Filter and render surface DTT trait bounds on `target_ty` from `clauses`,
/// suppressing kernel/ABI boilerplate (`Sized`, `Gate`, `Sealed`, `HasElim`,
/// `Eval`, `Expr`, `InferType`, and `TypeCheck<Dom::AsType>` when `Dom::AsTrait`
/// is already present) and attaching ATB index projections (`Idx = Val`).
fn render_bounds_for_target<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    target_ty: Ty<'tcx>,
    clauses: &[ty::Clause<'tcx>],
) -> Vec<String> {
    let sized_did = tcx.lang_items().sized_trait();
    let mut trait_refs: Vec<ty::TraitRef<'tcx>> = Vec::new();
    let mut atb_eqs: Vec<(Symbol, Ty<'tcx>)> = Vec::new();
    let mut as_trait_domains: Vec<DomainId> = Vec::new();

    for clause in clauses {
        match clause.kind().skip_binder() {
            ty::ClauseKind::Trait(tp) => {
                if tp.self_ty() != target_ty {
                    continue;
                }
                let tr_did = tp.def_id();
                if Some(tr_did) == sized_did {
                    continue;
                }
                if is_internal_supertrait(tcx, prog, tr_did) {
                    continue;
                }
                if let Some(&dom_id) = prog.as_trait_to_domain.get(&tr_did) {
                    as_trait_domains.push(dom_id);
                }
                trait_refs.push(tp.trait_ref);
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
                    let norm = normalize_input_proj(tcx, env, term_ty);
                    atb_eqs.push((assoc_name, norm));
                }
            }
            _ => {}
        }
    }

    let mut out: Vec<String> = Vec::new();
    for tr in trait_refs {
        if tr.def_id == prog.kernel.type_check {
            if let Some(arg_ty) = tr.args.types().nth(1) {
                let arg_norm = normalize_input_proj(tcx, env, arg_ty);
                if let TyKind::Adt(adt, _) = arg_norm.kind() {
                    if let Some(&dom_id) = prog.as_type_to_domain.get(&adt.did()) {
                        if as_trait_domains.contains(&dom_id) {
                            continue;
                        }
                    }
                }
            }
        }

        let path = pretty::clean_def_path(tcx, tr.def_id);
        let mut rendered_args: Vec<String> = Vec::new();
        for arg in tr.args.iter().skip(1) {
            match arg.kind() {
                GenericArgKind::Lifetime(lt) => {
                    if !lt.is_erased() {
                        rendered_args.push(lt.to_string());
                    }
                }
                GenericArgKind::Type(t) => {
                    let t_norm = normalize_input_proj(tcx, env, t);
                    rendered_args.push(pretty::pretty_ty(tcx, t_norm));
                }
                GenericArgKind::Const(c) => rendered_args.push(c.to_string()),
            }
        }
        if prog.as_trait_to_domain.contains_key(&tr.def_id) {
            for (idx_name, val_ty) in &atb_eqs {
                rendered_args.push(format!("{idx_name} = {}", pretty::pretty_ty(tcx, *val_ty)));
            }
        }
        let rendered = if rendered_args.is_empty() {
            path
        } else {
            format!("{path}<{}>", rendered_args.join(", "))
        };
        if !out.contains(&rendered) {
            out.push(rendered);
        }
    }
    out
}

/// Whether `tr_did` is an elaborated ABI or Rust sizing supertrait (`Sized`,
/// `MetaSized`, `PointeeSized`, `Gate`, `Sealed`, `HasElim`, `Expr`, `Eval`,
/// `InferType`) that should be omitted from surface hole obligation lists.
fn is_internal_supertrait(tcx: TyCtxt<'_>, prog: &Program<'_>, tr_did: DefId) -> bool {
    if Some(tr_did) == tcx.lang_items().sized_trait()
        || Some(tr_did) == tcx.lang_items().meta_sized_trait()
        || Some(tr_did) == tcx.lang_items().pointee_sized_trait()
        || tr_did == prog.kernel.expr_trait
        || tr_did == prog.kernel.eval_trait
        || tr_did == prog.kernel.infer_type
        || prog.gate_to_domain.contains_key(&tr_did)
    {
        return true;
    }
    tcx.opt_item_name(tr_did)
        .is_some_and(|n| n.as_str() == "HasElim")
        && tcx
            .opt_item_name(tcx.parent(tr_did))
            .is_some_and(|n| n.as_str() == "elim")
}

/// Normalize internal `<Arm* as Input>::Param` or `<LocalCapture as ComputeBlock>::Let`
/// projections inside expected bounds while leaving concrete surface types intact.
fn normalize_input_proj<'tcx>(
    tcx: TyCtxt<'tcx>,
    env: ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Ty<'tcx> {
    if !mentions_internal_proj(tcx, ty) {
        return ty;
    }
    let norm = compat::normalize_ty(tcx, env, ty);
    if norm.references_error() { ty } else { norm }
}

/// Whether `ty` mentions an internal `_match_k::Input` or `_block_k::ComputeBlock`
/// projection that should be normalized back to surface names.
fn mentions_internal_proj<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> bool {
    if let Some((assoc_did, _)) = compat::as_projection(ty) {
        let tr = tcx.parent(assoc_did);
        if tcx
            .opt_item_name(tr)
            .is_some_and(|n| matches!(n.as_str(), "Input" | "ComputeBlock"))
        {
            return true;
        }
    }
    match ty.kind() {
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => {
            args.types().any(|t| mentions_internal_proj(tcx, t))
        }
        TyKind::Tuple(tys) => tys.iter().any(|t| mentions_internal_proj(tcx, t)),
        _ => false,
    }
}
