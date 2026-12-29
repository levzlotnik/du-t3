//! Phase 2B — Targeted trait-solver queries (`InfCx` / `check_predicate`) run
//! inner-before-outer inside `Callbacks::after_expansion`:
//!
//! - Check 6: `ComputeBlock` `let` bindings (preempts `E0275` overflow on
//!   recursive callees like `let S: Mode::Value = Double<N>`!)
//! - Check 7: Expression scrutinees (`match Expr as Dom::Value<...>`)
//! - Check 8: `zstruct` literal field RHSs (`type Field = Rhs;`)
//! - Check 9: `zfn` arm / direct-body return RHSs (`type _Ret = Rhs;`)

use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_middle::ty::{self, EarlyBinder, GenericArgsRef, Ty, TyCtxt, TyKind, TypeVisitableExt};

use crate::compat::{self, CheckVerdict};
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{MatchScrut, Program, ZfnBody, ZfnId};

use super::solver_crawl::{self, NestedIssue};
use super::solver_return::check_arm_return_index;

/// Syntactically read the `InferType::Type` of a concrete carrier application
/// by instantiating its own `impl InferType` from `Program::infer_type_impls`,
/// stripping a leading `Eval<...>` (`HasEval::__NF`) projection first.
pub(crate) fn syntactic_infer_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    let mut current = ty;
    loop {
        if let Some((did, inner)) = compat::as_projection(current) {
            if did == prog.kernel.nf_assoc {
                current = inner;
                continue;
            }
            let TyKind::Alias(_, alias) = current.kind() else {
                return None;
            };
            for bound in assoc_type_bounds(tcx, prog, did, alias.args) {
                if let Some(as_type) = expected_as_type(tcx, prog, bound) {
                    if !as_type.has_infer() {
                        return Some(as_type);
                    }
                }
            }
            return None;
        }
        break;
    }
    let TyKind::Adt(adt, args) = current.kind() else {
        return None;
    };
    let adt_did = adt.did();
    let imp = prog.infer_type_impls.iter().find(|imp| {
        matches!(imp.self_ty.kind(), TyKind::Adt(self_adt, _) if self_adt.did() == adt_did)
    })?;
    let target = imp.target_ty?;
    let gens = tcx.generics_of(imp.impl_def_id);
    if gens.parent.is_some() || gens.own_params.len() != args.len() {
        return None;
    }
    let inst = EarlyBinder::bind(tcx, target)
        .instantiate(tcx, *args)
        .skip_normalization();
    if inst.has_infer() { None } else { Some(inst) }
}

/// Infer the DTT `AsType` of `rhs` in `param_env` by normalizing
/// `<rhs as du_t3::InferType>::Type`, and normalizing through
/// `HasEval::__NF` when `rhs` carries `OfType<T>`.
fn infer_dtt_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    rhs: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    if let Some(syntactic) = syntactic_infer_type(tcx, prog, rhs) {
        return Some(syntactic);
    }
    let proj = compat::new_projection(tcx, prog.kernel.infer_type_assoc, rhs);
    let norm = compat::normalize_ty(tcx, param_env, proj)?;
    if norm != proj && compat::as_projection(norm).is_none() {
        return Some(norm);
    }
    let eval_proj = compat::new_projection(tcx, prog.kernel.nf_assoc, norm);
    let eval_norm = compat::normalize_ty(tcx, param_env, eval_proj)?;
    if eval_norm == eval_proj || compat::as_projection(eval_norm).is_some() {
        None
    } else {
        Some(eval_norm)
    }
}

/// Extract the expected `Dom::AsType<Args...>` (if any) from a trait bound
/// `Dom::{Value, Canonical, Term}<Args...>` or `OfType<T>`.
fn expected_as_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    bound_tr: ty::TraitRef<'tcx>,
) -> Option<Ty<'tcx>> {
    if bound_tr.def_id == prog.kernel.of_type || bound_tr.def_id == prog.kernel.is_def_eq {
        return bound_tr.args.types().nth(1);
    }
    if let Some(dom_id) = prog.domain_judgement_to_domain(bound_tr.def_id) {
        let dom = prog.domain(dom_id)?;
        let expected_arity = tcx.generics_of(dom.as_type()).own_params.len();
        if bound_tr.args.len().saturating_sub(1) != expected_arity {
            return None;
        }
        let as_type_adt = tcx.adt_def(dom.as_type());
        let args = tcx.mk_args_from_iter(bound_tr.args.iter().skip(1));
        return Some(Ty::new_adt(tcx, as_type_adt, args));
    }
    None
}

/// Format a trait bound (without `Self`) cleanly for diagnostics.
fn format_bound<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, tr: ty::TraitRef<'tcx>) -> String {
    if tr.def_id == prog.kernel.is_def_eq {
        if let Some(target_ty) = tr.args.types().nth(1) {
            let synth = ty::TraitRef::new(tcx, prog.kernel.of_type, [tr.self_ty(), target_ty]);
            return pretty::pretty_trait_ref(tcx, prog, synth);
        }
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
    pretty::pretty_trait_ref(tcx, prog, tr)
}

/// Format an expression term for diagnostics, replacing internal
/// `BelowLookup` projections with a surface description.
pub(super) fn format_expr_term<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, ty: Ty<'tcx>) -> String {
    if let Some((did, _)) = compat::as_projection(ty) {
        if tcx.parent(did) == prog.kernel.below_lookup {
            return "non-structural recursive call".to_string();
        }
    }
    compat::format_dtt_ty(tcx, prog, ty)
}

/// Outcome of checking `rhs` against an expected trait bound `bound_tr`.
enum BoundCheck {
    Ok,
    /// Fast DTT type mismatch (`found_ty != expected_ty`) discovered via
    /// `<rhs as InferType>::Type` without risking `E0275` overflow.
    DttTypeMismatch {
        expected_bound: String,
        found_type: String,
    },
    /// General trait bound definitely unsatisfied via `InfCx`.
    TraitUnsatisfied { expected_bound: String },
}

/// Whether `ty` still mentions an unnormalized projection, alias, unevaluated
/// `zfn` application (`ZfnApp`), or nominal field projection anywhere inside it.
fn ty_is_reducible<'tcx>(prog: &Program<'tcx>, ty: Ty<'tcx>) -> bool {
    if compat::as_projection(ty).is_some() {
        return true;
    }
    match ty.kind() {
        TyKind::Adt(adt, args) => {
            prog.app_struct_to_zfn.contains_key(&adt.did())
                || prog.field_proj_to_zstruct.contains_key(&adt.did())
                || args.types().any(|t| ty_is_reducible(prog, t))
        }
        TyKind::Alias(_, ty::AliasTy { args, .. }) => {
            args.types().any(|t| ty_is_reducible(prog, t))
        }
        TyKind::Tuple(tys) => tys.iter().any(|t| ty_is_reducible(prog, t)),
        _ => false,
    }
}

/// Render the clean tail of a nested-expression diagnostic.
fn nested_issue_tail(issue: &NestedIssue) -> String {
    match &issue.expected {
        Some(expected) if issue.needs_let => format!(
            "does not satisfy `{expected}` in place; bind it in a `let` binding first"
        ),
        Some(expected) => format!("does not satisfy `{expected}`"),
        None => "cannot be normalized in place; bind it in a `let` binding first".to_string(),
    }
}

/// Attach the shared nested-expression metadata to a structured diagnostic.
fn with_nested_issue(diag: DttDiagnostic, issue: &NestedIssue) -> DttDiagnostic {
    let diag = match &issue.expected {
        Some(expected) => diag.with_expected(expected.clone()),
        None => diag,
    };
    let help = format!(
        "bind `{}` in a `let` binding before this expression and use the binding",
        issue.expr
    );
    diag.with_found(issue.expr.clone()).with_help(help)
}

/// Normalize a DTT type expression in `param_env` via Rust projection
/// normalization and `HasEval::__NF` when it still contains reducible
/// `ZfnApp` / field-projection nodes.
fn normalize_dtt_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    let norm = compat::normalize_ty(tcx, param_env, ty)?;
    if !ty_is_reducible(prog, norm) {
        return Some(norm);
    }
    Some(compat::eval_normalize(tcx, prog.kernel.nf_assoc, param_env, norm).unwrap_or(norm))
}

/// Check whether `rhs` satisfies trait bound `bound_tr` in `param_env`.
fn check_rhs_against_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    rhs: Ty<'tcx>,
    bound_tr: ty::TraitRef<'tcx>,
) -> BoundCheck {
    if let Some(exp_ty) = expected_as_type(tcx, prog, bound_tr) {
        let Some(exp_norm) = normalize_dtt_type(tcx, prog, param_env, exp_ty) else {
            return BoundCheck::Ok;
        };
        if ty_is_reducible(prog, exp_norm) {
            return BoundCheck::Ok;
        }
        if let Some(raw_found) = infer_dtt_type(tcx, prog, param_env, rhs) {
            let Some(found_ty) = normalize_dtt_type(tcx, prog, param_env, raw_found) else {
                return BoundCheck::Ok;
            };
            if found_ty == exp_norm && !matches!(rhs.kind(), TyKind::Param(_)) {
                return BoundCheck::Ok;
            }
            if found_ty != exp_norm {
                if !ty_is_reducible(prog, found_ty) {
                    let exp_is_rigid = matches!(exp_norm.kind(), TyKind::Adt(..) | TyKind::Param(_));
                    let found_is_rigid =
                        matches!(found_ty.kind(), TyKind::Adt(..) | TyKind::Param(_));
                    if exp_is_rigid && found_is_rigid {
                        return BoundCheck::DttTypeMismatch {
                            expected_bound: format_bound(tcx, prog, bound_tr),
                            found_type: compat::format_dtt_ty(tcx, prog, found_ty),
                        };
                    }
                } else if let (TyKind::Adt(exp_adt, _), TyKind::Adt(found_adt, _)) =
                    (exp_norm.kind(), found_ty.kind())
                {
                    if !prog.app_struct_to_zfn.contains_key(&found_adt.did())
                        && !prog.field_proj_to_zstruct.contains_key(&found_adt.did())
                        && exp_adt.did() != found_adt.did()
                    {
                        return BoundCheck::DttTypeMismatch {
                            expected_bound: format_bound(tcx, prog, bound_tr),
                            found_type: compat::format_dtt_ty(tcx, prog, found_ty),
                        };
                    }
                }
            }
        }
    }

    let subject = if bound_tr.def_id == prog.kernel.is_def_eq {
        compat::new_projection(tcx, prog.kernel.infer_type_assoc, rhs)
    } else {
        rhs
    };
    let new_args = tcx.mk_args_from_iter(
        std::iter::once(ty::GenericArg::from(subject)).chain(bound_tr.args.iter().skip(1)),
    );
    let inst_tr = ty::TraitRef::new_from_args(tcx, bound_tr.def_id, new_args);
    let pred = ty::Binder::dummy(ty::PredicateKind::Clause(ty::ClauseKind::Trait(
        ty::TraitPredicate {
            trait_ref: inst_tr,
            polarity: ty::PredicatePolarity::Positive,
        },
    )));
    match compat::check_predicate(tcx, param_env, tcx.mk_predicate(pred)) {
        CheckVerdict::Unsatisfied => BoundCheck::TraitUnsatisfied {
            expected_bound: format_bound(tcx, prog, bound_tr),
        },
        CheckVerdict::OkOrAmbig | CheckVerdict::Overflow => BoundCheck::Ok,
    }
}

/// Whether `ty` contains a projection of `assoc_def_id` anywhere inside it.
fn ty_mentions_assoc<'tcx>(ty: Ty<'tcx>, assoc_def_id: DefId) -> bool {
    if let Some((did, self_ty)) = compat::as_projection(ty) {
        if did == assoc_def_id {
            return true;
        }
        if ty_mentions_assoc(self_ty, assoc_def_id) {
            return true;
        }
    }
    match ty.kind() {
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => args
            .types()
            .any(|t| ty_mentions_assoc(t, assoc_def_id)),
        TyKind::Tuple(tys) => tys.iter().any(|t| ty_mentions_assoc(t, assoc_def_id)),
        _ => false,
    }
}

/// Extract trait bounds declared on an associated type `assoc_def_id` on a
/// trait, instantiated with `trait_args`.
pub(crate) fn assoc_type_bounds<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    assoc_def_id: DefId,
    trait_args: GenericArgsRef<'tcx>,
) -> Vec<ty::TraitRef<'tcx>> {
    let sized_did = tcx.lang_items().sized_trait();
    let mut out = Vec::new();
    for clause in compat::item_bounds(tcx, assoc_def_id, trait_args) {
        let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
            continue;
        };
        if Some(tp.def_id()) == sized_did {
            continue;
        }
        if tp.def_id() == prog.kernel.is_def_eq {
            if let Some((infer_did, inner_self)) = compat::as_projection(tp.self_ty()) {
                if infer_did == prog.kernel.infer_type_assoc
                    && matches!(compat::as_projection(inner_self), Some((did, _)) if did == assoc_def_id)
                {
                    if let Some(target_ty) = tp.trait_ref.args.types().nth(1) {
                        if !ty_mentions_assoc(target_ty, assoc_def_id) {
                            out.push(tp.trait_ref);
                        }
                    }
                    continue;
                }
            }
        }
        if matches!(compat::as_projection(tp.self_ty()), Some((did, _)) if did == assoc_def_id) {
            if tp
                .trait_ref
                .args
                .types()
                .skip(1)
                .any(|t| ty_mentions_assoc(t, assoc_def_id))
            {
                continue;
            }
            out.push(tp.trait_ref);
        }
    }
    out
}

/// Run all Phase 2B targeted trait-solver checks (inner-before-outer).
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    check_compute_blocks(tcx, prog, sink);
    check_expr_scrutinees(tcx, prog, sink);
    check_struct_lits(tcx, prog, sink);
    check_clause_returns(tcx, prog, sink);
}

/// Check 6 — `ComputeBlock` `let` bindings (preempts `E0275` on recursive RHSs).
fn check_compute_blocks<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &bid in &prog.local_blocks {
        let Some(blk) = prog.blocks.get(&bid) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(blk.owner_fn));
        let Some(local_mod) = bid.0.as_local() else {
            continue;
        };

        let mut trait_impls: Vec<(DefId, DefId)> = Vec::new();
        for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
            if !tcx.impl_is_of_trait(impl_local) {
                continue;
            }
            let impl_did = impl_local.to_def_id();
            let tr = compat::impl_trait_ref(tcx, impl_did);
            if tcx.opt_parent(tr.def_id) == Some(bid.0) {
                trait_impls.push((tr.def_id, impl_did));
            }
        }

        for &let_name in &blk.let_names {
            let Some((trait_did, impl_did, trait_assoc_did)) = trait_impls.iter().find_map(|&(tr_did, im_did)| {
                compat::assoc_items(tcx, tr_did)
                    .into_iter()
                    .find(|(n, _, _)| *n == let_name)
                    .map(|(_, d, _)| (tr_did, im_did, d))
            }) else {
                continue;
            };
            let _ = trait_did;
            let Some((_, rhs_ty, rhs_span)) =
                compat::impl_assoc_type_by_def(tcx, impl_did, trait_assoc_did)
            else {
                continue;
            };
            if prog.ty_contains_hole(rhs_ty) {
                continue;
            }

            let env = compat::param_env(tcx, impl_did);
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let bounds = assoc_type_bounds(tcx, prog, trait_assoc_did, impl_tr.args);
            let mut reported = false;
            for b in bounds {
                if expected_as_type(tcx, prog, b).is_none() {
                    continue;
                }
                match check_rhs_against_bound(tcx, prog, env, rhs_ty, b) {
                    BoundCheck::Ok => {}
                    BoundCheck::DttTypeMismatch {
                        expected_bound,
                        found_type,
                    } => {
                        let rhs_str = format_expr_term(tcx, prog, rhs_ty);
                        let message = format!(
                            "[dtt] let binding `{let_name}` in `{fn_name}` expects `{expected_bound}`, but `{rhs_str}` has type `{found_type}`"
                        );
                        tcx.dcx().struct_span_err(rhs_span, message.clone()).emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::LetBoundMismatch, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), rhs_span))
                                .with_expected(expected_bound)
                                .with_found(found_type),
                        );
                        reported = true;
                        break;
                    }
                    BoundCheck::TraitUnsatisfied { expected_bound } => {
                        let rhs_str = format_expr_term(tcx, prog, rhs_ty);
                        let message = format!(
                            "[dtt] let binding `{let_name}` in `{fn_name}` expects `{expected_bound}`, which `{rhs_str}` does not satisfy"
                        );
                        tcx.dcx().struct_span_err(rhs_span, message.clone()).emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::LetBoundMismatch, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), rhs_span))
                                .with_expected(expected_bound)
                                .with_found(rhs_str),
                        );
                        reported = true;
                        break;
                    }
                }
            }
            if !reported {
                if let Some(issue) = solver_crawl::diagnose_nested(tcx, prog, env, rhs_ty) {
                    let message = format!(
                        "[dtt] let binding `{let_name}` in `{fn_name}` has {} `{}` that {}",
                        issue.noun,
                        issue.expr,
                        nested_issue_tail(&issue),
                    );
                    tcx.dcx().struct_span_err(rhs_span, message.clone()).emit();
                    let diag = DttDiagnostic::error(DiagKind::LetBoundMismatch, message)
                        .with_span(diag::span_info(tcx.sess.source_map(), rhs_span));
                    sink.push(with_nested_issue(diag, &issue));
                }
            }
        }
        if let Some((_, tail_ty, tail_span)) =
            compat::impl_assoc_type_by_def(tcx, blk.impl_def_id.to_def_id(), blk.return_assoc)
        {
            if !prog.is_child_helper_proj(tcx, tail_ty) && !prog.ty_contains_hole(tail_ty) {
                let tail_env = compat::param_env(tcx, blk.impl_def_id.to_def_id());
                if let Some(issue) = solver_crawl::diagnose_nested(tcx, prog, tail_env, tail_ty) {
                    let message = format!(
                        "[dtt] return expression in `{fn_name}` has {} `{}` that {}",
                        issue.noun,
                        issue.expr,
                        nested_issue_tail(&issue),
                    );
                    tcx.dcx().struct_span_err(tail_span, message.clone()).emit();
                    let diag = DttDiagnostic::error(DiagKind::ReturnTypeMismatch, message)
                        .with_span(diag::span_info(tcx.sess.source_map(), tail_span));
                    sink.push(with_nested_issue(diag, &issue));
                }
            }
        }
    }
}

/// Every impl belonging to `root_fn` that can carry a delegation obligation to
/// a child expression-scrutinee match.
fn tree_impls<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, root_fn: ZfnId) -> Vec<LocalDefId> {
    let mut out = Vec::new();
    let Some(zfn) = prog.zfns.get(&root_fn) else {
        return out;
    };
    match zfn.body {
        ZfnBody::Direct { eval_impl, .. } | ZfnBody::Match { eval_impl, .. } => {
            if let Some(im) = eval_impl {
                out.push(im);
            }
        }
    }
    if let Some(local_mod) = zfn.id.0.as_local() {
        for im in compat::local_impls_in_mod(tcx, local_mod) {
            if tcx.impl_is_of_trait(im) && !out.contains(&im) {
                out.push(im);
            }
        }
    }
    for &mid in &zfn.matches {
        if let Some(m) = prog.matches.get(&mid) {
            for arm in &m.arms {
                if let Some(im) = arm.eval_impl {
                    if !out.contains(&im) {
                        out.push(im);
                    }
                }
            }
        }
        if let Some(local_mod) = mid.0.as_local() {
            for im in compat::local_impls_in_mod(tcx, local_mod) {
                if tcx.impl_is_of_trait(im) && !out.contains(&im) {
                    out.push(im);
                }
            }
        }
    }
    for &bid in &zfn.blocks {
        if let Some(b) = prog.blocks.get(&bid) {
            if !out.contains(&b.impl_def_id) {
                out.push(b.impl_def_id);
            }
        }
        if let Some(local_mod) = bid.0.as_local() {
            for im in compat::local_impls_in_mod(tcx, local_mod) {
                if tcx.impl_is_of_trait(im) && !out.contains(&im) {
                    out.push(im);
                }
            }
        }
    }
    for &sid in &zfn.struct_lits {
        if let Some(s) = prog.struct_lits.get(&sid) {
            if !out.contains(&s.impl_def_id) {
                out.push(s.impl_def_id);
            }
        }
    }
    out
}

/// Check 7 — Expression scrutinees (`match Expr as Dom::Value<...>`).
fn check_expr_scrutinees<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &mid in &prog.local_matches {
        let Some(m) = prog.matches.get(&mid) else {
            continue;
        };
        let MatchScrut::Expr { slot, .. } = m.scrut else {
            continue;
        };
        let Some(dom) = prog.domain(m.scrut_dom) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(m.root_fn));

        'impls: for impl_local in tree_impls(tcx, prog, m.root_fn) {
            let impl_did = impl_local.to_def_id();
            if tcx.parent(impl_did) == m.id.0 {
                continue;
            }
            let env = compat::param_env(tcx, impl_did);
            for (pred_clause, _) in compat::explicit_predicates_of(tcx, impl_did) {
                let ty::ClauseKind::Trait(tp) = pred_clause.kind().skip_binder() else {
                    continue;
                };
                if tcx.parent(tp.def_id()) != m.id.0 {
                    continue;
                }
                let (scrut_ty, expected_as_type) = if matches!(
                    tp.self_ty().kind(),
                    TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator
                ) {
                    let non_self = compat::term_args(&tp.trait_ref.args.as_slice()[1..]);
                    let Some(raw_scrut_ty) = non_self.get(slot).and_then(|a| a.as_type()) else {
                        continue;
                    };
                    let scrut_ty = match compat::as_projection(raw_scrut_ty) {
                        Some((nf_did, inner)) if nf_did == prog.kernel.nf_assoc => inner,
                        _ => raw_scrut_ty,
                    };
                    (scrut_ty, None)
                } else {
                    let Some((elim_assoc, raw_scrut_ty)) = compat::as_projection(tp.self_ty())
                    else {
                        continue;
                    };
                    if Some(elim_assoc) != dom.small_elim_assoc()
                        && Some(elim_assoc) != dom.large_elim_assoc()
                    {
                        continue;
                    }
                    let scrut_ty = match compat::as_projection(raw_scrut_ty) {
                        Some((nf_did, inner)) if nf_did == prog.kernel.nf_assoc => inner,
                        _ => raw_scrut_ty,
                    };
                    let elim_args = match tp.self_ty().kind() {
                        TyKind::Alias(_, alias) => alias.args,
                        _ => continue,
                    };
                    let elim_own = tcx.generics_of(elim_assoc).own_params.len();
                    let total = elim_args.len();
                    let end = total.saturating_sub(elim_own);
                    let dom_args = tcx
                        .mk_args_from_iter(elim_args.iter().skip(1).take(end.saturating_sub(1)));
                    let as_type = Ty::new_adt(tcx, tcx.adt_def(dom.as_type()), dom_args);
                    let Some(as_type_norm) = compat::normalize_ty(tcx, env, as_type) else {
                        continue;
                    };
                    (scrut_ty, Some(as_type_norm))
                };
                if prog.ty_contains_hole(scrut_ty) {
                    continue;
                }
                let Some(found_ty) = infer_dtt_type(tcx, prog, env, scrut_ty) else {
                    if let Some(issue) = solver_crawl::diagnose_nested(tcx, prog, env, scrut_ty) {
                        let message = format!(
                            "[dtt] match scrutinee in `{fn_name}` has {} `{}` that {}",
                            issue.noun,
                            issue.expr,
                            nested_issue_tail(&issue),
                        );
                        tcx.dcx().struct_span_err(m.span, message.clone()).emit();
                        let diag = DttDiagnostic::error(DiagKind::ScrutineeTypeMismatch, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), m.span));
                        sink.push(with_nested_issue(diag, &issue));
                        break 'impls;
                    }
                    continue;
                };
                let outer_matches = if let Some(exp_norm) = expected_as_type {
                    found_ty == exp_norm
                        || !matches!(exp_norm.kind(), TyKind::Adt(..) | TyKind::Param(_))
                        || !matches!(found_ty.kind(), TyKind::Adt(..) | TyKind::Param(_))
                } else {
                    match found_ty.kind() {
                        TyKind::Adt(found_adt, _) => found_adt.did() == dom.as_type(),
                        _ => true,
                    }
                };
                if outer_matches {
                    if let Some(issue) = solver_crawl::diagnose_nested(tcx, prog, env, scrut_ty) {
                        let message = format!(
                            "[dtt] match scrutinee in `{fn_name}` has {} `{}` that {}",
                            issue.noun,
                            issue.expr,
                            nested_issue_tail(&issue),
                        );
                        tcx.dcx().struct_span_err(m.span, message.clone()).emit();
                        let diag = DttDiagnostic::error(DiagKind::ScrutineeTypeMismatch, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), m.span));
                        sink.push(with_nested_issue(diag, &issue));
                        break 'impls;
                    }
                    continue;
                }
                let dom_name = compat::clean_def_path(tcx, m.scrut_dom.def_id());
                let label = compat::format_dtt_ty(tcx, prog, scrut_ty);
                let expected = format!("{dom_name}::Value");
                let found_type = compat::format_dtt_ty(tcx, prog, found_ty);
                let message = format!(
                    "[dtt] match scrutinee `{label}` in `{fn_name}` expects `{expected}`, but has type `{found_type}`"
                );
                tcx.dcx().struct_span_err(m.span, message.clone()).emit();
                sink.push(
                    DttDiagnostic::error(DiagKind::ScrutineeTypeMismatch, message)
                        .with_span(diag::span_info(tcx.sess.source_map(), m.span))
                        .with_expected(expected)
                        .with_found(found_type),
                );
                break 'impls;
            }
        }
    }
}

/// Check 8 — `zstruct` literal field RHSs (`type Field = Rhs;`).
fn check_struct_lits<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &sl_id in &prog.local_struct_lits {
        let Some(sl) = prog.struct_lits.get(&sl_id) else {
            continue;
        };
        let Some(zs) = prog.zstructs.get(&sl.target_dom) else {
            continue;
        };
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(sl.owner_fn));
        let dom_name = compat::clean_def_path(tcx, zs.id.0);
        let impl_did = sl.impl_def_id.to_def_id();
        let env = compat::param_env(tcx, impl_did);

        for item in &zs.items {
            if !matches!(item.kind, ty::AssocKind::Type { .. })
                || !tcx.generics_of(item.def_id).own_params.is_empty()
            {
                continue;
            }
            let Some((_, rhs_ty, rhs_span)) =
                compat::impl_assoc_type_by_def(tcx, impl_did, item.def_id)
            else {
                continue;
            };
            if prog.ty_contains_hole(rhs_ty) {
                continue;
            }
            if let Some(issue) = solver_crawl::diagnose_nested(tcx, prog, env, rhs_ty) {
                let message = format!(
                    "[dtt] field `{}` of `{dom_name}` in `{fn_name}` has {} `{}` that {}",
                    item.name,
                    issue.noun,
                    issue.expr,
                    nested_issue_tail(&issue),
                );
                tcx.dcx().struct_span_err(rhs_span, message.clone()).emit();
                let diag = DttDiagnostic::error(DiagKind::StructFieldTypeMismatch, message)
                    .with_span(diag::span_info(tcx.sess.source_map(), rhs_span));
                sink.push(with_nested_issue(diag, &issue));
                continue;
            }
            let bounds = assoc_type_bounds(tcx, prog, item.def_id, sl.iface_trait_ref.args);
            for b in bounds {
                if expected_as_type(tcx, prog, b).is_none() {
                    continue;
                }
                match check_rhs_against_bound(tcx, prog, env, rhs_ty, b) {
                    BoundCheck::Ok => {}
                    BoundCheck::DttTypeMismatch {
                        expected_bound,
                        found_type,
                    } => {
                        let rhs_str = format_expr_term(tcx, prog, rhs_ty);
                        let message = format!(
                            "[dtt] field `{}` of `{dom_name}` in `{fn_name}` expects `{expected_bound}`, found `{rhs_str}` (`{found_type}`)",
                            item.name
                        );
                        tcx.dcx().struct_span_err(rhs_span, message.clone()).emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::StructFieldTypeMismatch, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), rhs_span))
                                .with_expected(expected_bound)
                                .with_found(found_type),
                        );
                        break;
                    }
                    BoundCheck::TraitUnsatisfied { expected_bound } => {
                        let rhs_str = format_expr_term(tcx, prog, rhs_ty);
                        let message = format!(
                            "[dtt] field `{}` of `{dom_name}` in `{fn_name}` expects `{expected_bound}`, which `{rhs_str}` does not satisfy",
                            item.name
                        );
                        tcx.dcx().struct_span_err(rhs_span, message.clone()).emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::StructFieldTypeMismatch, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), rhs_span))
                                .with_expected(expected_bound)
                                .with_found(rhs_str),
                        );
                        break;
                    }
                }
            }
        }
    }
}

/// Check 9 — `zfn` arm / direct-body return RHSs (`_ReturnCheck` and `_match_k::ArmCheck`).
fn check_clause_returns<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let mut targets: Vec<(ZfnId, LocalDefId)> = Vec::new();
    for &zid in &prog.local_zfns {
        if let Some(zfn) = prog.zfns.get(&zid) {
            if let ZfnBody::Direct {
                return_check_impl: Some(im),
                ..
            } = zfn.body
            {
                targets.push((zid, im));
            }
        }
    }
    for &mid in &prog.local_matches {
        if let Some(m) = prog.matches.get(&mid) {
            for arm in &m.arms {
                if let Some(im) = arm.arm_check_impl {
                    targets.push((m.root_fn, im));
                }
            }
        }
    }

    for (root_zfn, impl_local) in targets {
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(root_zfn));
        let impl_did = impl_local.to_def_id();
        let impl_tr = compat::impl_trait_ref(tcx, impl_did);
        let Some(out_assoc) = compat::assoc_items(tcx, impl_tr.def_id)
            .into_iter()
            .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
            .last()
            .map(|(_, d, _)| d)
        else {
            continue;
        };
        let Some((_, out_ty, out_span)) =
            compat::impl_assoc_type_by_def(tcx, impl_did, out_assoc)
        else {
            continue;
        };
        if prog.is_child_helper_proj(tcx, out_ty) || prog.ty_contains_hole(out_ty) {
            continue;
        }

        let env = compat::param_env(tcx, impl_did);
        let bounds = assoc_type_bounds(tcx, prog, out_assoc, impl_tr.args);
        if check_arm_return_index(tcx, prog, env, out_assoc, impl_tr.args, &fn_name, out_ty, out_span, sink) {
            continue;
        }
        for b in bounds {
            if expected_as_type(tcx, prog, b).is_none() {
                continue;
            }
            match check_rhs_against_bound(tcx, prog, env, out_ty, b) {
                BoundCheck::Ok => {}
                BoundCheck::DttTypeMismatch {
                    expected_bound,
                    found_type,
                } => {
                    let rhs_str = format_expr_term(tcx, prog, out_ty);
                    let message = format!(
                        "[dtt] return expression `{rhs_str}` in `{fn_name}` does not satisfy `{expected_bound}` (found `{found_type}`)"
                    );
                    tcx.dcx().struct_span_err(out_span, message.clone()).emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::ReturnTypeMismatch, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), out_span))
                            .with_expected(expected_bound)
                            .with_found(found_type),
                    );
                    break;
                }
                BoundCheck::TraitUnsatisfied { expected_bound } => {
                    let rhs_str = format_expr_term(tcx, prog, out_ty);
                    let message = format!(
                        "[dtt] return expression `{rhs_str}` in `{fn_name}` does not satisfy `{expected_bound}`"
                    );
                    tcx.dcx().struct_span_err(out_span, message.clone()).emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::ReturnTypeMismatch, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), out_span))
                            .with_expected(expected_bound)
                            .with_found(rhs_str),
                    );
                    break;
                }
            }
        }
    }

    if tcx.dcx().has_errors().is_none() {
        check_can_call_return_nested(tcx, prog, sink);
    }
}

/// Crawl nested expressions inside direct-body `impl __CanCall for Dtt::Evaluator`
/// and match-arm `impl Arm*__CanCall for Dtt::Evaluator` return RHSs, where the
/// real `__CanCall` supertrait `ParamEnv` is in scope.
fn check_can_call_return_nested<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let mut mods: Vec<(ZfnId, LocalDefId)> = Vec::new();
    for &zid in &prog.local_zfns {
        if let Some(zfn) = prog.zfns.get(&zid) {
            if matches!(zfn.body, ZfnBody::Direct { .. }) {
                if let Some(local_mod) = zid.0.as_local() {
                    mods.push((zid, local_mod));
                }
            }
        }
    }
    for &mid in &prog.local_matches {
        if let Some(m) = prog.matches.get(&mid) {
            if let Some(local_mod) = mid.0.as_local() {
                mods.push((m.root_fn, local_mod));
            }
        }
    }

    for (root_zfn, local_mod) in mods {
        let mod_did = local_mod.to_def_id();
        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(root_zfn));
        for impl_local in compat::local_impls_in_mod(tcx, local_mod) {
            if !tcx.impl_is_of_trait(impl_local) {
                continue;
            }
            let impl_did = impl_local.to_def_id();
            let tr = compat::impl_trait_ref(tcx, impl_did);
            if tcx.opt_parent(tr.def_id) != Some(mod_did) {
                continue;
            }
            if !matches!(
                tr.self_ty().kind(),
                TyKind::Adt(adt, _) if adt.did() == prog.kernel.dtt_evaluator
            ) {
                continue;
            }
            let Some(out_assoc) = compat::assoc_items(tcx, tr.def_id)
                .into_iter()
                .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
                .last()
                .map(|(_, d, _)| d)
            else {
                continue;
            };
            let Some((_, out_ty, out_span)) =
                compat::impl_assoc_type_by_def(tcx, impl_did, out_assoc)
            else {
                continue;
            };
            if prog.is_child_helper_proj(tcx, out_ty) || prog.ty_contains_hole(out_ty) {
                continue;
            }
            let inner_out = match compat::as_projection(out_ty) {
                Some((did, inner)) if did == prog.kernel.nf_assoc => inner,
                _ => out_ty,
            };
            if let TyKind::Adt(adt, _) = inner_out.kind() {
                if let Some(entry) = prog.exprs.get(&adt.did()) {
                    if let crate::program::ExprKind::PiApp(app) = &entry.kind {
                        if tcx.opt_parent(app.sig.mod_id.0) == Some(mod_did) {
                            continue;
                        }
                    }
                }
            }
            let env = compat::param_env(tcx, impl_did);
            if let Some(issue) = solver_crawl::diagnose_nested(tcx, prog, env, out_ty) {
                let message = format!(
                    "[dtt] return expression in `{fn_name}` has {} `{}` that {}",
                    issue.noun,
                    issue.expr,
                    nested_issue_tail(&issue),
                );
                tcx.dcx().struct_span_err(out_span, message.clone()).emit();
                let diag = DttDiagnostic::error(DiagKind::ReturnTypeMismatch, message)
                    .with_span(diag::span_info(tcx.sess.source_map(), out_span));
                sink.push(with_nested_issue(diag, &issue));
            }
        }
    }
}
