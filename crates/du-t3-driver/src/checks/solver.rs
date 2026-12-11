//! Phase 2B — Targeted trait-solver queries (`InfCx` / `check_predicate`) run
//! inner-before-outer inside `Callbacks::after_expansion`:
//!
//! - Check 6: `ComputeBlock` `let` bindings (preempts `E0275` overflow on
//!   recursive callees like `let S: Mode::AsTrait = Double::Call<N>`!)
//! - Check 7: Expression scrutinees (`match Expr as Dom::AsTrait<...>`)
//! - Check 8: `zstruct` literal field RHSs (`type Field = Rhs;`)
//! - Check 9: `zfn` arm / direct-body return RHSs (`type _Ret = Rhs;`)

use rustc_hir::def_id::DefId;
use rustc_middle::ty::{self, GenericArgsRef, Ty, TyCtxt, TyKind};

use crate::compat::{self, CheckVerdict};
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{Domain, Program, ZfnDef, ZfnKind};

/// Display name of the enclosing user-facing function.
fn display_fn_name<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, zfn: &ZfnDef<'tcx>) -> String {
    let mut cur = zfn;
    while let ZfnKind::NestedMatch { parent, .. } = cur.kind {
        if let Some(p) = prog.functions.get(&parent) {
            cur = p;
        } else {
            break;
        }
    }
    compat::clean_def_path(tcx, cur.mod_id)
}

/// Infer the DTT `AsType` of `rhs` in `param_env` by normalizing
/// `<rhs as du_t3::InferType>::Type`, falling back to
/// `<<rhs as du_t3::InferType>::Type as du_t3::Eval>::Out` when `rhs` carries
/// `TypeCheck<T>` (which constrains `InferType::Type: IsDefEq<T>`, equating
/// `Eval::Out` rather than `InferType::Type` itself). Never triggers recursive
/// `CanCall` overflow because `CanCall::Out` carries `AsTrait` →
/// `TypeCheck<AsType>` in `param_env`.
fn infer_dtt_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    rhs: Ty<'tcx>,
) -> Option<Ty<'tcx>> {
    let type_assoc = compat::assoc_items(tcx, prog.kernel.infer_type)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "Type")?
        .1;
    let proj = compat::new_projection(tcx, type_assoc, rhs);
    let norm = compat::normalize_ty(tcx, param_env, proj);
    if norm != proj && compat::as_projection(norm).is_none() {
        return Some(norm);
    }
    let eval_out = compat::assoc_items(tcx, prog.kernel.eval_trait)
        .into_iter()
        .find(|(n, _, _)| n.as_str() == "Out")?
        .1;
    let eval_proj = compat::new_projection(tcx, eval_out, norm);
    let eval_norm = compat::normalize_ty(tcx, param_env, eval_proj);
    if eval_norm == eval_proj || compat::as_projection(eval_norm).is_some() {
        None
    } else {
        Some(eval_norm)
    }
}

/// Extract the expected `Dom::AsType<Args...>` (if any) from a trait bound
/// `Dom::AsTrait<Args...>` or `TypeCheck<T>`.
fn expected_as_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    bound_tr: ty::TraitRef<'tcx>,
) -> Option<Ty<'tcx>> {
    if bound_tr.def_id == prog.kernel.type_check {
        return bound_tr.args.types().nth(1);
    }
    if let Some(&dom_id) = prog.as_trait_to_domain.get(&bound_tr.def_id) {
        let dom = prog.domains.get(&dom_id)?;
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
fn format_bound<'tcx>(tcx: TyCtxt<'tcx>, tr: ty::TraitRef<'tcx>) -> String {
    pretty::pretty_trait_ref(tcx, tr)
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

/// Check whether `rhs` satisfies trait bound `bound_tr` (where `bound_tr.self_ty()`
/// will be replaced by `rhs`) in `param_env`.
/// Whether `ty` still mentions a projection or alias anywhere inside it.
fn ty_has_alias<'tcx>(ty: Ty<'tcx>) -> bool {
    if compat::as_projection(ty).is_some() {
        return true;
    }
    match ty.kind() {
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => {
            args.types().any(ty_has_alias)
        }
        TyKind::Tuple(tys) => tys.iter().any(ty_has_alias),
        _ => false,
    }
}

fn check_rhs_against_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    rhs: Ty<'tcx>,
    bound_tr: ty::TraitRef<'tcx>,
) -> BoundCheck {
    if let Some(exp_ty) = expected_as_type(tcx, prog, bound_tr) {
        let exp_norm = compat::normalize_ty(tcx, param_env, exp_ty);
        if ty_has_alias(exp_norm) {
            return BoundCheck::Ok;
        }
        if let Some(found_ty) = infer_dtt_type(tcx, prog, param_env, rhs) {
            if found_ty == exp_norm {
                return BoundCheck::Ok;
            }
            if !ty_has_alias(found_ty) {
                let exp_is_rigid = matches!(exp_norm.kind(), TyKind::Adt(..) | TyKind::Param(_));
                let found_is_rigid =
                    matches!(found_ty.kind(), TyKind::Adt(..) | TyKind::Param(_));
                if exp_is_rigid && found_is_rigid {
                    return BoundCheck::DttTypeMismatch {
                        expected_bound: format_bound(tcx, bound_tr),
                        found_type: compat::format_dtt_ty(tcx, found_ty),
                    };
                }
            } else if let (TyKind::Adt(exp_adt, _), TyKind::Adt(found_adt, _)) =
                (exp_norm.kind(), found_ty.kind())
            {
                if exp_adt.did() != found_adt.did() {
                    return BoundCheck::DttTypeMismatch {
                        expected_bound: format_bound(tcx, bound_tr),
                        found_type: compat::format_dtt_ty(tcx, found_ty),
                    };
                }
            }
        }
    }

    let new_args = tcx.mk_args_from_iter(
        std::iter::once(ty::GenericArg::from(rhs)).chain(bound_tr.args.iter().skip(1)),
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
            expected_bound: format_bound(tcx, bound_tr),
        },
        CheckVerdict::OkOrAmbig | CheckVerdict::Overflow => BoundCheck::Ok,
    }
}

/// Whether `ty` contains a projection of `assoc_def_id` anywhere inside it
/// (e.g. an elaborated `AsTrait` supertrait `TypeCheck<AsType<T, Self::N>>`
/// referencing the associated type `Out` currently being checked).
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
/// trait, instantiated with `trait_args` (substituting `Self` and trait type
/// params).
fn assoc_type_bounds<'tcx>(
    tcx: TyCtxt<'tcx>,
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
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let fn_name = display_fn_name(tcx, prog, zfn);

        for blk in &zfn.blocks {
            let impl_did = blk.impl_def_id.to_def_id();
            let env = compat::explicit_param_env(tcx, impl_did);
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let full_env = || compat::param_env(tcx, impl_did);

            for &let_name in &blk.let_names {
                let Some((_, trait_assoc_did, _)) = compat::assoc_items(tcx, blk.compute_trait)
                    .into_iter()
                    .find(|(n, _, _)| *n == let_name)
                else {
                    continue;
                };
                let Some((_, rhs_ty, rhs_span)) =
                    compat::impl_assoc_type(tcx, impl_did, let_name.as_str())
                else {
                    continue;
                };

                let bounds = assoc_type_bounds(tcx, trait_assoc_did, impl_tr.args);
                for b in bounds {
                    if expected_as_type(tcx, prog, b).is_none() {
                        continue;
                    }
                    let first = check_rhs_against_bound(tcx, prog, env, rhs_ty, b);
                    let result = match first {
                        BoundCheck::TraitUnsatisfied { .. } => {
                            check_rhs_against_bound(tcx, prog, full_env(), rhs_ty, b)
                        }
                        other => other,
                    };
                    match result {
                        BoundCheck::Ok => {}
                        BoundCheck::DttTypeMismatch {
                            expected_bound,
                            found_type,
                        } => {
                            let rhs_str = compat::format_dtt_ty(tcx, rhs_ty);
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
                            break;
                        }
                        BoundCheck::TraitUnsatisfied { expected_bound } => {
                            let rhs_str = compat::format_dtt_ty(tcx, rhs_ty);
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
                            break;
                        }
                    }
                }
            }
        }
    }
}

/// Whether `node` belongs to the function tree rooted at `root`.
fn in_tree<'tcx>(prog: &Program<'tcx>, mut node: DefId, root: DefId) -> bool {
    loop {
        if node == root {
            return true;
        }
        let Some(zfn) = prog.functions.get(&node) else {
            return false;
        };
        match zfn.kind {
            ZfnKind::NestedMatch { parent, .. } => node = parent,
            _ => return false,
        }
    }
}

/// Every impl that can carry a delegation obligation to a child match of
/// `root`: body evaluations, arm evaluations, blocks, and literals.
fn tree_impls<'tcx>(prog: &Program<'tcx>, root: DefId) -> Vec<rustc_hir::def_id::LocalDefId> {
    let mut out = Vec::new();
    for (&fn_id, zfn) in &prog.functions {
        if !in_tree(prog, fn_id, root) {
            continue;
        }
        if let Some(im) = zfn.eval_impl {
            out.push(im);
        }
        for arm in &zfn.arms {
            if let Some(im) = arm.eval_impl {
                out.push(im);
            }
        }
        out.extend(zfn.blocks.iter().map(|blk| blk.impl_def_id));
        out.extend(zfn.struct_lits.iter().map(|sl| sl.impl_def_id));
    }
    out
}

/// Check 7 — Expression scrutinees (`match Expr as Dom::AsTrait<...>`). The
/// child's `HasElim` obligation rides the parent computation directly, or a
/// parent `_block_k` / `_struct_k` / `_match_j` impl when nested.
fn check_expr_scrutinees<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let ZfnKind::NestedMatch {
            parent,
            is_expr_scrut: true,
            ..
        } = zfn.kind
        else {
            continue;
        };
        let Some(scrut_dom_id) = zfn.scrut_dom else {
            continue;
        };
        let Some(dom) = prog.domains.get(&scrut_dom_id) else {
            continue;
        };
        let Some(parent_fn) = prog.functions.get(&parent) else {
            continue;
        };
        let fn_name = display_fn_name(tcx, prog, parent_fn);

        'impls: for impl_local in tree_impls(prog, parent) {
            let impl_did = impl_local.to_def_id();
            let env = compat::explicit_param_env(tcx, impl_did);
            for (pred_clause, _) in compat::explicit_predicates_of(tcx, impl_did) {
                let ty::ClauseKind::Trait(tp) = pred_clause.kind().skip_binder() else {
                    continue;
                };
                if tcx.parent(tp.def_id()) != zfn.mod_id {
                    continue;
                }
                let Some((elim_assoc, scrut_ty)) = compat::as_projection(tp.self_ty()) else {
                    continue;
                };
                if tcx.item_name(elim_assoc).as_str() != "Elim" {
                    continue;
                }
                let elim_args = match tp.self_ty().kind() {
                    TyKind::Alias(_, alias) => alias.args,
                    _ => continue,
                };
                let elim_own = tcx.generics_of(elim_assoc).own_params.len();
                let total = elim_args.len();
                let end = total.saturating_sub(elim_own);
                let dom_args =
                    tcx.mk_args_from_iter(elim_args.iter().skip(1).take(end.saturating_sub(1)));
                let as_type = Ty::new_adt(tcx, tcx.adt_def(dom.as_type()), dom_args);
                let exp_norm = compat::normalize_ty(tcx, env, as_type);
                let Some(found_ty) = infer_dtt_type(tcx, prog, env, scrut_ty) else {
                    continue;
                };
                if found_ty == exp_norm {
                    continue;
                }
                if !matches!(exp_norm.kind(), TyKind::Adt(..) | TyKind::Param(_))
                    || !matches!(found_ty.kind(), TyKind::Adt(..) | TyKind::Param(_))
                {
                    continue;
                }
                let dom_name = compat::clean_def_path(tcx, scrut_dom_id);
                let label = compat::format_dtt_ty(tcx, scrut_ty);
                let expected = format!("{dom_name}::AsTrait");
                let found_type = compat::format_dtt_ty(tcx, found_ty);
                let message = format!(
                    "[dtt] match scrutinee `{label}` in `{fn_name}` expects `{expected}`, but has type `{found_type}`"
                );
                tcx.dcx().struct_span_err(zfn.span, message.clone()).emit();
                sink.push(
                    DttDiagnostic::error(DiagKind::ScrutineeTypeMismatch, message)
                        .with_span(diag::span_info(tcx.sess.source_map(), zfn.span))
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
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let fn_name = display_fn_name(tcx, prog, zfn);

        for sl in &zfn.struct_lits {
            let Some(dom_id) = sl.target_dom else {
                continue;
            };
            let Some(Domain::Zstruct(zs)) = prog.domains.get(&dom_id) else {
                continue;
            };
            let dom_name = compat::clean_def_path(tcx, dom_id);
            let impl_did = sl.impl_def_id.to_def_id();
            let env = compat::param_env(tcx, impl_did);

            for item in &zs.items {
                if !matches!(item.kind, ty::AssocKind::Type { .. }) {
                    continue;
                }
                let Some((_, rhs_ty, rhs_span)) =
                    compat::impl_assoc_type(tcx, impl_did, item.name.as_str())
                else {
                    continue;
                };
                let bounds = assoc_type_bounds(tcx, item.def_id, sl.iface_trait_ref.args);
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
                            let rhs_str = compat::format_dtt_ty(tcx, rhs_ty);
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
                            let rhs_str = compat::format_dtt_ty(tcx, rhs_ty);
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
}

/// Check 9 — `zfn` arm / direct-body return RHSs (`type _Ret = Rhs;` on
/// `_ReturnCheck` and `type Result = Rhs;` on `_match_k::ArmCheck`).
fn check_clause_returns<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let fn_name = display_fn_name(tcx, prog, zfn);

        let mut return_impls: Vec<(rustc_hir::def_id::LocalDefId, &str)> = Vec::new();
        if let Some(im) = zfn.return_check_impl {
            return_impls.push((im, "_Ret"));
        }
        for arm in &zfn.arms {
            if let Some(im) = arm.arm_check_impl {
                return_impls.push((im, "Result"));
            }
        }

        for (impl_local, assoc_name) in return_impls {
            let impl_did = impl_local.to_def_id();
            let Some((_, out_ty, out_span)) = compat::impl_assoc_type(tcx, impl_did, assoc_name)
            else {
                continue;
            };
            if matches!(compat::as_projection(out_ty), Some((did, _)) if {
                let p = tcx.parent(tcx.parent(did));
                let n = tcx.opt_item_name(p).map(|s| s.as_str().to_string());
                matches!(n.as_deref(), Some(s) if s.starts_with("_match_") || s.starts_with("_block_") || s.starts_with("_struct_"))
            }) {
                continue;
            }

            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let Some(out_assoc) = compat::assoc_items(tcx, impl_tr.def_id)
                .into_iter()
                .find(|(n, _, _)| n.as_str() == assoc_name)
                .map(|(_, d, _)| d)
            else {
                continue;
            };

            let env = compat::param_env(tcx, impl_did);
            let bounds = assoc_type_bounds(tcx, out_assoc, impl_tr.args);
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
                        let rhs_str = compat::format_dtt_ty(tcx, out_ty);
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
                        let rhs_str = compat::format_dtt_ty(tcx, out_ty);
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
    }
}
