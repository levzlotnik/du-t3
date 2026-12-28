//! Phase 2A, Check 2 — Constructor validity, arity, and strict match-arm
//! field bounds.
//!
//! Preempts rustc's `E0271`/`E0284` on `_match_k::Arm{Ctor}` `Input` /
//! `HasEval` impls AND closes the partial-arm gap.
//! Permits only:
//! 1. Exact declared constructor bounds (instantiated at the pattern args).
//! 2. The principled narrowing `OfType<Dom::AsType<Args...>>` →
//!    `Dom::Value<Args...>` (sound because Check 4 closes `InferType`).

use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LocalModId};
use rustc_middle::ty::{self, GenericArgsRef, TyCtxt, TyKind};

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{DomainId, DomainRef, MatchDef, Program};

/// Check constructor membership and strict pattern-variable bounds across all
/// local `_match_k` modules.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let sized_did = tcx.lang_items().sized_trait();

    for &match_id in &prog.local_matches {
        let Some(m) = prog.matches.get(&match_id) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(m.root_fn));
        let scrut_dom_id = m.scrut_dom;
        let scrut_dom_name = compat::clean_def_path(tcx, scrut_dom_id.def_id());
        let expected_scrut_atbs = expected_scrut_atbs(tcx, prog, m, scrut_dom_id);

        for arm in &m.arms {
            if arm.eval_impl.is_none() {
                continue;
            }
            let Some(input_impl) = arm.input_impl else {
                continue;
            };
            let Some(scrut_ty) = arm.scrut_ty else {
                continue;
            };
            let TyKind::Adt(ctor_adt, ctor_args) = scrut_ty.kind() else {
                continue;
            };
            let ctor_did = ctor_adt.did();

            let ctor_owner: Option<DomainId> = prog
                .ctor_to_zenum
                .get(&ctor_did)
                .map(|&(zid, _)| DomainId::Zenum(zid))
                .or_else(|| {
                    prog.zstructs
                        .values()
                        .find(|s| s.data == ctor_did)
                        .map(|s| DomainId::Zstruct(s.id))
                })
                .or_else(|| {
                    prog.decl_zfns
                        .values()
                        .find(|d| d.lambda == ctor_did)
                        .map(|d| DomainId::DeclZfn(d.id))
                });

            match ctor_owner {
                Some(owner_dom) if owner_dom == scrut_dom_id => {}
                Some(owner_dom) => {
                    let ctor_name = compat::clean_def_path(tcx, ctor_did);
                    let owner_name = compat::clean_def_path(tcx, owner_dom.def_id());
                    let message = format!(
                        "[dtt] constructor `{ctor_name}` belongs to `{owner_name}`, not scrutinee domain `{scrut_dom_name}` in `{fn_name}`"
                    );
                    tcx.dcx().struct_span_err(arm.span, message.clone()).emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::WrongArmConstructor, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), arm.span))
                            .with_expected(scrut_dom_name.clone())
                            .with_found(owner_name),
                    );
                    continue;
                }
                None => {
                    let ctor_name = compat::clean_def_path(tcx, ctor_did);
                    let message = format!(
                        "[dtt] `{ctor_name}` is not a constructor of `{scrut_dom_name}` in `{fn_name}`"
                    );
                    tcx.dcx().struct_span_err(arm.span, message.clone()).emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::WrongArmConstructor, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), arm.span))
                            .with_expected(scrut_dom_name.clone())
                            .with_found(ctor_name),
                    );
                    continue;
                }
            }

            let (bounds_owner, coord_count) = match prog.domain(scrut_dom_id) {
                Some(DomainRef::Zenum(z)) => z
                    .ctors
                    .iter()
                    .find(|c| c.def_id == ctor_did)
                    .map_or((ctor_did, 0), |c| {
                        (
                            c.normal_form_impl.or(c.infer_impl).unwrap_or(ctor_did),
                            c.coord_count,
                        )
                    }),
                Some(DomainRef::Zstruct(s)) => (
                    s.data_normal_form_impl
                        .or(s.data_infer_impl)
                        .unwrap_or(ctor_did),
                    tcx.generics_of(s.as_type).own_params.len(),
                ),
                _ => (ctor_did, 0),
            };

            let expected_preds: Vec<ty::TraitRef<'tcx>> = compat::predicates_of(tcx, bounds_owner)
                .into_iter()
                .filter_map(|(clause, _)| {
                    let inst = compat::instantiate_clause(tcx, clause, ctor_args);
                    let ty::ClauseKind::Trait(tp) = inst.kind().skip_binder() else {
                        return None;
                    };
                    if Some(tp.def_id()) == sized_did {
                        return None;
                    }
                    Some(tp.trait_ref)
                })
                .collect();

            let mut pat_param_indices: Vec<(u32, usize)> = Vec::new();
            for (arg_idx, arg) in ctor_args.iter().enumerate() {
                if arg_idx < coord_count {
                    continue;
                }
                if let Some(ty) = arg.as_type() {
                    if let TyKind::Param(p) = ty.kind() {
                        pat_param_indices.push((p.index, arg_idx));
                    }
                }
            }

            if pat_param_indices.is_empty() {
                continue;
            }

            let impl_preds = compat::explicit_predicates_of(tcx, input_impl.to_def_id());
            for (param_idx, _ctor_arg_idx) in &pat_param_indices {
                let param_ty_matches = |ty: ty::Ty<'tcx>| {
                    matches!(ty.kind(), TyKind::Param(p) if p.index == *param_idx)
                        || (compat::as_projection(ty).is_some()
                            && ty_mentions_param(ty, *param_idx))
                };

                let written: Vec<(ty::TraitRef<'tcx>, rustc_span::Span)> = impl_preds
                    .iter()
                    .filter_map(|(c, sp)| {
                        let ty::ClauseKind::Trait(tp) = c.kind().skip_binder() else {
                            return None;
                        };
                        if Some(tp.def_id()) == sized_did
                            || tp.def_id() == prog.kernel.has_eval_trait
                        {
                            return None;
                        }
                        if param_ty_matches(tp.self_ty()) {
                            Some((tp.trait_ref, *sp))
                        } else {
                            None
                        }
                    })
                    .collect();

                let expected_for_param: Vec<ty::TraitRef<'tcx>> = expected_preds
                    .iter()
                    .copied()
                    .filter(|tr| param_ty_matches(tr.self_ty()))
                    .collect();

                for (w_tr, w_span) in &written {
                    let allowed = expected_for_param
                        .iter()
                        .any(|e_tr| trait_bound_allowed(tcx, prog, *w_tr, *e_tr))
                        || projection_atb_consistent(
                            tcx,
                            prog,
                            scrut_dom_id,
                            ctor_did,
                            ctor_args,
                            *w_tr,
                            &expected_scrut_atbs,
                        );
                    if !allowed {
                        let param_name = tcx
                            .generics_of(input_impl)
                            .param_at(*param_idx as usize, tcx)
                            .name;
                        let written_str = format_arm_bound(tcx, prog, *w_tr);
                        let expected_str = if expected_for_param.is_empty() {
                            "<none>".to_string()
                        } else {
                            expected_for_param
                                .iter()
                                .map(|tr| format_arm_bound(tcx, prog, *tr))
                                .collect::<Vec<_>>()
                                .join(" + ")
                        };
                        let ctor_name = tcx.item_name(ctor_did);
                        let span = if w_span.is_dummy() { arm.span } else { *w_span };
                        let message = format!(
                            "[dtt] match arm bound mismatch on `{param_name}` in `{ctor_name}` arm of `{fn_name}`: wrote `{written_str}`, but `{ctor_name}` declares `{expected_str}`"
                        );
                        let help = format!(
                            "change `{param_name}`'s bound to `{expected_str}` (extra or mismatched arm bounds are forbidden in DTT)"
                        );
                        let mut err = tcx.dcx().struct_span_err(span, message.clone());
                        err.help(help.clone());
                        err.emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::ArmBoundMismatch, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), span))
                                .with_expected(expected_str.clone())
                                .with_found(written_str)
                                .with_suggestion(
                                    format!("bind `{param_name}` as `{expected_str}`"),
                                    expected_str,
                                )
                                .with_help(help),
                        );
                    }
                }
            }
        }
    }
}

/// Return `true` iff a written pattern-variable bound `written` is permitted
/// given the constructor's declared bound `expected`.
fn trait_bound_allowed<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    written: ty::TraitRef<'tcx>,
    expected: ty::TraitRef<'tcx>,
) -> bool {
    if written == expected {
        return true;
    }

    if written.def_id == prog.kernel.is_def_eq
        && expected.def_id == prog.kernel.is_def_eq
        && written.def_id == expected.def_id
    {
        let w_rhs = written.args.types().nth(1);
        let e_rhs = expected.args.types().nth(1);
        if let (Some(w_rhs), Some(e_rhs)) = (w_rhs, e_rhs) {
            if ty_eq_ignoring_nf(tcx, prog, written.self_ty(), expected.self_ty())
                && ty_eq_ignoring_nf(tcx, prog, w_rhs, e_rhs)
            {
                return true;
            }
        }
    }

    if let (Some(w_dom), Some(e_dom)) = (
        prog.domain_judgement_to_domain(written.def_id),
        prog.domain_judgement_to_domain(expected.def_id),
    ) {
        if w_dom == e_dom {
            let w_tys: Vec<_> = written.args.types().skip(1).collect();
            let e_tys: Vec<_> = expected.args.types().skip(1).collect();
            if w_tys == e_tys {
                return true;
            }
        }
    }

    if expected.def_id == prog.kernel.of_type {
        if let Some(expected_type_arg) = expected.args.types().nth(1) {
            if let TyKind::Adt(as_type_adt, as_type_args) = expected_type_arg.kind() {
                if let Some(&dom_id) = prog.as_type_to_domain.get(&as_type_adt.did()) {
                    if prog.domain_judgement_to_domain(written.def_id) == Some(dom_id)
                        && type_args_match(written.args, as_type_args)
                    {
                        return true;
                    }
                }
            }
        }
    }

    if written.def_id == prog.kernel.of_type {
        if let Some(written_type_arg) = written.args.types().nth(1) {
            if let TyKind::Adt(as_type_adt, as_type_args) = written_type_arg.kind() {
                if let Some(&dom_id) = prog.as_type_to_domain.get(&as_type_adt.did()) {
                    if prog.domain_judgement_to_domain(expected.def_id) == Some(dom_id)
                        && type_args_match(expected.args, as_type_args)
                    {
                        return true;
                    }
                }
            }
        }
    }

    let _ = tcx;
    false
}

/// Compare the non-`Self` type arguments of a trait ref against `AsType<...>`.
fn type_args_match<'tcx>(
    trait_args: GenericArgsRef<'tcx>,
    as_type_args: GenericArgsRef<'tcx>,
) -> bool {
    let t_tys: Vec<_> = trait_args.types().skip(1).collect();
    let a_tys: Vec<_> = as_type_args.types().collect();
    t_tys == a_tys
}

/// Strip `<X as HasEval>::__NF` wrappers from `ty`.
fn strip_nf<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, ty: ty::Ty<'tcx>) -> ty::Ty<'tcx> {
    if let Some((did, inner)) = compat::as_projection(ty) {
        if did == prog.kernel.nf_assoc {
            return strip_nf(tcx, prog, inner);
        }
    }
    ty
}

/// Structural type equality modulo `<X as HasEval>::__NF` wrappers.
fn ty_eq_ignoring_nf<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    a: ty::Ty<'tcx>,
    b: ty::Ty<'tcx>,
) -> bool {
    let a = strip_nf(tcx, prog, a);
    let b = strip_nf(tcx, prog, b);
    if a == b {
        return true;
    }
    match (a.kind(), b.kind()) {
        (TyKind::Adt(da, aa), TyKind::Adt(db, ab)) if da.did() == db.did() => {
            types_eq_ignoring_nf(tcx, prog, aa.types(), ab.types())
        }
        (TyKind::Alias(_, ala), TyKind::Alias(_, alb)) => {
            match (ala.kind, alb.kind) {
                (
                    ty::AliasTyKind::Projection { def_id: da },
                    ty::AliasTyKind::Projection { def_id: db },
                ) if da == db => {
                    types_eq_ignoring_nf(tcx, prog, ala.args.types(), alb.args.types())
                }
                _ => false,
            }
        }
        (TyKind::Tuple(ta), TyKind::Tuple(tb)) => {
            types_eq_ignoring_nf(tcx, prog, ta.iter(), tb.iter())
        }
        (TyKind::Slice(ia), TyKind::Slice(ib))
        | (TyKind::Array(ia, _), TyKind::Array(ib, _)) => ty_eq_ignoring_nf(tcx, prog, *ia, *ib),
        (TyKind::Ref(_, ia, ma), TyKind::Ref(_, ib, mb))
        | (TyKind::RawPtr(ia, ma), TyKind::RawPtr(ib, mb))
            if ma == mb =>
        {
            ty_eq_ignoring_nf(tcx, prog, *ia, *ib)
        }
        _ => false,
    }
}

/// Pairwise structural equality over two type iterators modulo `__NF`.
fn types_eq_ignoring_nf<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    a: impl Iterator<Item = ty::Ty<'tcx>>,
    b: impl Iterator<Item = ty::Ty<'tcx>>,
) -> bool {
    let a: Vec<_> = a.collect();
    let b: Vec<_> = b.collect();
    a.len() == b.len()
        && a.into_iter()
            .zip(b)
            .all(|(x, y)| ty_eq_ignoring_nf(tcx, prog, x, y))
}

/// Collect the match scrutinee's expected ATB index RHS per index associated
/// item, recovered structurally from the match module's generated assertion
/// functions (`<S as Intro<...>>::I as IsDefEq<Rhs>`).
fn expected_scrut_atbs<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    m: &MatchDef<'tcx>,
    scrut_dom_id: DomainId,
) -> Vec<(DefId, ty::Ty<'tcx>)> {
    let Some(intro_trait) = intro_trait_of(prog, scrut_dom_id) else {
        return Vec::new();
    };
    let Some(local_mod) = m.id.0.as_local() else {
        return Vec::new();
    };
    let mut out: Vec<(DefId, ty::Ty<'tcx>)> = Vec::new();
    for item_id in tcx
        .hir_module_items(LocalModId::new_unchecked(local_mod))
        .free_items()
    {
        let did = item_id.owner_id.to_def_id();
        if tcx.def_kind(did) != DefKind::Fn {
            continue;
        }
        for clause in compat::explicit_predicates_of(tcx, did).into_iter().map(|(c, _)| c) {
            let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                continue;
            };
            if tp.def_id() != prog.kernel.is_def_eq {
                continue;
            }
            let lhs = tp.self_ty();
            let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
                continue;
            };
            let Some((assoc_did, _)) = compat::as_projection(lhs) else {
                continue;
            };
            if tcx.parent(assoc_did) != intro_trait {
                continue;
            }
            if !out.iter().any(|(a, _)| *a == assoc_did) {
                out.push((assoc_did, rhs));
            }
        }
    }
    out
}

/// Intro trait of a domain, if it is an indexed `zenum`.
fn intro_trait_of(prog: &Program<'_>, dom_id: DomainId) -> Option<DefId> {
    match prog.domain(dom_id)? {
        DomainRef::Zenum(z) => Some(z.intro_trait),
        _ => None,
    }
}

/// Validate a user-written projection ATB refinement on an arm pattern
/// parameter against the constructor's index assignment and the match
/// scrutinee's expected ATB index.
fn projection_atb_consistent<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    scrut_dom_id: DomainId,
    ctor_did: DefId,
    ctor_args: GenericArgsRef<'tcx>,
    written: ty::TraitRef<'tcx>,
    expected_scrut: &[(DefId, ty::Ty<'tcx>)],
) -> bool {
    if written.def_id != prog.kernel.is_def_eq {
        return false;
    }
    let lhs = written.self_ty();
    let Some((idx_assoc, _)) = compat::as_projection(lhs) else {
        return false;
    };
    let Some(intro_trait) = intro_trait_of(prog, scrut_dom_id) else {
        return false;
    };
    if tcx.parent(idx_assoc) != intro_trait {
        return false;
    }
    let Some(rhs) = written.args.types().nth(1) else {
        return false;
    };
    let Some(expected_rhs) = expected_scrut
        .iter()
        .find(|(a, _)| *a == idx_assoc)
        .map(|(_, t)| *t)
    else {
        return true;
    };
    let Some(intro_impl) = prog.domain(scrut_dom_id).and_then(|d| match d {
        DomainRef::Zenum(z) => z
            .ctors
            .iter()
            .find(|c| c.def_id == ctor_did)
            .and_then(|c| c.intro_impl),
        _ => None,
    }) else {
        return false;
    };
    let Some(impl_assoc) = tcx
        .associated_items(intro_impl)
        .in_definition_order()
        .find(|a| a.trait_item_def_id() == Some(idx_assoc))
    else {
        return false;
    };
    let ctor_expr = tcx
        .type_of(impl_assoc.def_id)
        .instantiate(tcx, ctor_args)
        .skip_normalization();
    ty_matches_with_subst(tcx, prog, ctor_expr, expected_rhs, lhs, rhs)
}

/// Check that `pattern` matches `target` where occurrences of `lhs` in
/// `pattern` may be replaced by `rhs`.
fn ty_matches_with_subst<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    pattern: ty::Ty<'tcx>,
    target: ty::Ty<'tcx>,
    lhs: ty::Ty<'tcx>,
    rhs: ty::Ty<'tcx>,
) -> bool {
    if ty_eq_ignoring_nf(tcx, prog, pattern, lhs) {
        return ty_eq_ignoring_nf(tcx, prog, target, rhs);
    }
    let pattern = strip_nf(tcx, prog, pattern);
    let target = strip_nf(tcx, prog, target);
    if pattern == target {
        return true;
    }
    match (pattern.kind(), target.kind()) {
        (TyKind::Adt(da, aa), TyKind::Adt(db, ab)) if da.did() == db.did() => {
            args_match_with_subst(tcx, prog, aa.types(), ab.types(), lhs, rhs)
        }
        (TyKind::Alias(_, ala), TyKind::Alias(_, alb)) => {
            match (ala.kind, alb.kind) {
                (
                    ty::AliasTyKind::Projection { def_id: da },
                    ty::AliasTyKind::Projection { def_id: db },
                ) if da == db => args_match_with_subst(
                    tcx,
                    prog,
                    ala.args.types(),
                    alb.args.types(),
                    lhs,
                    rhs,
                ),
                _ => false,
            }
        }
        (TyKind::Tuple(ta), TyKind::Tuple(tb)) => {
            args_match_with_subst(tcx, prog, ta.iter(), tb.iter(), lhs, rhs)
        }
        (TyKind::Slice(ia), TyKind::Slice(ib))
        | (TyKind::Array(ia, _), TyKind::Array(ib, _)) => {
            ty_matches_with_subst(tcx, prog, *ia, *ib, lhs, rhs)
        }
        (TyKind::Ref(_, ia, ma), TyKind::Ref(_, ib, mb))
        | (TyKind::RawPtr(ia, ma), TyKind::RawPtr(ib, mb))
            if ma == mb =>
        {
            ty_matches_with_subst(tcx, prog, *ia, *ib, lhs, rhs)
        }
        _ => false,
    }
}

/// Pairwise `ty_matches_with_subst` over two type iterators.
fn args_match_with_subst<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    pattern: impl Iterator<Item = ty::Ty<'tcx>>,
    target: impl Iterator<Item = ty::Ty<'tcx>>,
    lhs: ty::Ty<'tcx>,
    rhs: ty::Ty<'tcx>,
) -> bool {
    let p: Vec<_> = pattern.collect();
    let t: Vec<_> = target.collect();
    p.len() == t.len()
        && p.into_iter()
            .zip(t)
            .all(|(x, y)| ty_matches_with_subst(tcx, prog, x, y, lhs, rhs))
}

/// Whether `ty` mentions the generic parameter at `index` anywhere inside.
fn ty_mentions_param(ty: ty::Ty<'_>, index: u32) -> bool {
    match ty.kind() {
        TyKind::Param(p) => p.index == index,
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => args
            .types()
            .any(|inner| ty_mentions_param(inner, index)),
        TyKind::Tuple(tys) => tys.iter().any(|inner| ty_mentions_param(inner, index)),
        TyKind::Slice(inner) | TyKind::Array(inner, _) => ty_mentions_param(*inner, index),
        TyKind::Ref(_, inner, _) | TyKind::RawPtr(inner, _) => {
            ty_mentions_param(*inner, index)
        }
        _ => false,
    }
}

/// Render an arm bound in surface syntax without internal lowered trait names.
fn format_arm_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    tr: ty::TraitRef<'tcx>,
) -> String {
    if tr.def_id == prog.kernel.is_def_eq {
        let lhs = tr.self_ty();
        let Some(rhs) = tr.args.types().nth(1) else {
            return pretty::pretty_trait_ref_structural(tcx, prog, tr);
        };
        let rhs_str = pretty::pretty_ty_structural(tcx, prog, rhs);
        if let Some((assoc_did, _)) = compat::as_projection(lhs) {
            if prog.intro_to_domain.contains_key(&tcx.parent(assoc_did)) {
                return format!("{} = {rhs_str}", tcx.item_name(assoc_did));
            }
        }
        return format!(
            "{} = {rhs_str}",
            pretty::pretty_ty_structural(tcx, prog, lhs)
        );
    }
    if let Some(dom_id) = prog.domain_judgement_to_domain(tr.def_id) {
        let dom_path = compat::clean_def_path(tcx, dom_id.def_id());
        let args: Vec<String> = tr
            .args
            .types()
            .skip(1)
            .map(|ty| pretty::pretty_ty_structural(tcx, prog, ty))
            .collect();
        return if args.is_empty() {
            format!("{dom_path}::Value")
        } else {
            format!("{dom_path}::Value<{}>", args.join(", "))
        };
    }
    if tr.def_id == prog.kernel.of_type {
        if let Some(arg) = tr.args.types().nth(1) {
            return format!(
                "OfType<{}>",
                pretty::pretty_ty_structural(tcx, prog, arg)
            );
        }
    }
    pretty::pretty_trait_ref_structural(tcx, prog, tr)
}
