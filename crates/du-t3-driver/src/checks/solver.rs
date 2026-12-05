//! Phase 2B — Targeted trait-solver queries (`InfCx` / `check_predicate`) run
//! inner-before-outer inside `Callbacks::after_expansion`:
//!
//! - Check 6: `ComputeBlock` `let` bindings (preempts `E0275` overflow on
//!   recursive callees like `let S: Mode::AsTrait = Double::Call<N>`!)
//! - Check 7: Expression scrutinees (`match Expr as Dom::AsTrait<...>`)
//! - Check 8: `zstruct` literal field RHSs (`type Field = Rhs;`)
//! - Check 9: `zfn` arm / direct-body return RHSs (`type Out = Rhs;`)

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
/// `<rhs as du_t3::InferType>::Type`. Returns `Some(ty)` if it normalized cleanly
/// to a non-projection concrete/param type (never triggers recursive `Eval`
/// overflow because `Eval::Out` carries `AsTrait` → `TypeCheck<AsType>` in
/// `param_env`!).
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
    if norm == proj || compat::as_projection(norm).is_some() {
        None
    } else {
        Some(norm)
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
fn check_rhs_against_bound<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ty::ParamEnv<'tcx>,
    rhs: Ty<'tcx>,
    bound_tr: ty::TraitRef<'tcx>,
) -> BoundCheck {
    if let Some(exp_ty) = expected_as_type(tcx, prog, bound_tr) {
        let exp_norm = compat::normalize_ty(tcx, param_env, exp_ty);
        if let Some(found_ty) = infer_dtt_type(tcx, prog, param_env, rhs) {
            if found_ty != exp_norm {
                let exp_is_rigid = matches!(exp_norm.kind(), TyKind::Adt(..) | TyKind::Param(_));
                let found_is_rigid = matches!(found_ty.kind(), TyKind::Adt(..) | TyKind::Param(_));
                if exp_is_rigid && found_is_rigid {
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

/// Whether `bound_tr` is the DTT point judgement of the scrutinee domain
/// `scrut_dom_id`: its `Dom::AsTrait<...>`, or a `TypeCheck<T>` whose `T` is
/// not known to belong to a different domain. Every other bound on the
/// scrutinee slot (the implicit `Sized`, Rust trait bounds) is left to rustc.
fn is_scrut_point_judgement<'tcx>(
    prog: &Program<'tcx>,
    scrut_dom_id: DefId,
    bound_tr: ty::TraitRef<'tcx>,
) -> bool {
    if prog.as_trait_to_domain.get(&bound_tr.def_id) == Some(&scrut_dom_id) {
        return true;
    }
    if bound_tr.def_id != prog.kernel.type_check {
        return false;
    }
    match bound_tr.args.types().nth(1).map(|t| t.kind()) {
        Some(TyKind::Adt(adt, _)) => {
            prog.as_type_to_domain.get(&adt.did()) == Some(&scrut_dom_id)
        }
        Some(TyKind::Param(_)) | None => true,
        _ => false,
    }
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
            let env = compat::param_env(tcx, impl_did);
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);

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
                    match check_rhs_against_bound(tcx, prog, env, rhs_ty, b) {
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

/// Check 7 — Expression scrutinees (`match Expr as Dom::AsTrait<...>`). The
/// child's `Eval` obligation rides the parent's clause impls directly, or the
/// parent's `_block_k` / `_struct_k` impls when the match is a block tail or
/// nested inside a literal value.
fn check_expr_scrutinees<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let ZfnKind::NestedMatch {
            parent,
            is_expr_scrut: true,
            ref scrut_text,
        } = zfn.kind
        else {
            continue;
        };
        let (Some(slot), Some(scrut_dom_id), Some(child_eval_did)) =
            (zfn.scrut_slot, zfn.scrut_dom, zfn.eval_trait)
        else {
            continue;
        };
        let Some(parent_fn) = prog.functions.get(&parent) else {
            continue;
        };
        let fn_name = display_fn_name(tcx, prog, parent_fn);

        let carrier_impls: Vec<rustc_hir::def_id::LocalDefId> = parent_fn
            .blocks
            .iter()
            .map(|blk| blk.impl_def_id)
            .chain(parent_fn.struct_lits.iter().map(|sl| sl.impl_def_id))
            .collect();
        let impl_ids = parent_fn
            .clauses
            .iter()
            .map(|clause| clause.impl_def_id)
            .chain(carrier_impls);

        for impl_local in impl_ids {
            let impl_did = impl_local.to_def_id();
            let env = compat::param_env(tcx, impl_did);
            for (pred_clause, _) in compat::explicit_predicates_of(tcx, impl_did) {
                let ty::ClauseKind::Trait(tp) = pred_clause.kind().skip_binder() else {
                    continue;
                };
                if tp.def_id() != child_eval_did {
                    continue;
                }
                let eval_args = tp.trait_ref.args;
                let Some(scrut_ty) = compat::term_args(&eval_args.as_slice()[1..])
                    .get(slot)
                    .and_then(|a| a.as_type())
                else {
                    continue;
                };

                let mut checked = false;
                for (ev_pred, _) in compat::predicates_of(tcx, child_eval_did) {
                    let inst = compat::instantiate_clause(tcx, ev_pred, eval_args);
                    let ty::ClauseKind::Trait(ind_tp) = inst.kind().skip_binder() else {
                        continue;
                    };
                    if ind_tp.self_ty() != scrut_ty {
                        continue;
                    }
                    if !is_scrut_point_judgement(prog, scrut_dom_id, ind_tp.trait_ref) {
                        continue;
                    }
                    let res = check_rhs_against_bound(tcx, prog, env, scrut_ty, ind_tp.trait_ref);
                    match res {
                        BoundCheck::Ok => {}
                        BoundCheck::DttTypeMismatch { found_type, .. } => {
                            let dom_name = compat::clean_def_path(tcx, scrut_dom_id);
                            let label = compat::format_dtt_ty(tcx, scrut_ty);
                            let _ = scrut_text;
                            let expected = format!("{dom_name}::AsTrait");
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
                            checked = true;
                            break;
                        }
                        BoundCheck::TraitUnsatisfied { expected_bound } => {
                            let label = compat::format_dtt_ty(tcx, scrut_ty);
                            let _ = scrut_text;
                            let message = format!(
                                "[dtt] match scrutinee `{label}` in `{fn_name}` does not satisfy `{expected_bound}`"
                            );
                            tcx.dcx().struct_span_err(zfn.span, message.clone()).emit();
                            sink.push(
                                DttDiagnostic::error(DiagKind::ScrutineeTypeMismatch, message)
                                    .with_span(diag::span_info(tcx.sess.source_map(), zfn.span))
                                    .with_expected(expected_bound)
                                    .with_found(label),
                            );
                            checked = true;
                            break;
                        }
                    }
                }
                if checked {
                    break;
                }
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

/// Check 9 — `zfn` arm / body return RHSs (`type Out = Rhs;`).
fn check_clause_returns<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let fn_name = display_fn_name(tcx, prog, zfn);

        for clause in &zfn.clauses {
            let Some((out_ty, out_span)) = clause.out else {
                continue;
            };
            if matches!(compat::as_projection(out_ty), Some((did, _)) if {
                let p = tcx.parent(tcx.parent(did));
                let n = tcx.opt_item_name(p).map(|s| s.as_str().to_string());
                matches!(n.as_deref(), Some(s) if s.starts_with("_match_") || s.starts_with("_block_"))
            }) {
                continue;
            }

            let impl_did = clause.impl_def_id.to_def_id();
            let impl_tr = compat::impl_trait_ref(tcx, impl_did);
            let Some(out_assoc) = compat::assoc_items(tcx, impl_tr.def_id)
                .into_iter()
                .find(|(n, _, _)| n.as_str() == "Out")
                .map(|(_, d, _)| d)
            else {
                continue;
            };

            let env = compat::param_env(tcx, impl_did);
            let bounds = assoc_type_bounds(tcx, out_assoc, impl_tr.args);
            for b in bounds {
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
