//! Phase 2B — Real `tcx`-level `IsDefEq` definitional-equality check.
//!
//! Inspects local `where`-clauses and local `fn` bodies (via HIR +
//! [`compat::lower_hir_ty`], without triggering body `typeck` diagnostics or
//! rustc `.long-type-*.txt` disk dumps) for concrete `L: IsDefEq<R>`
//! obligations, normalizes both sides directly through
//! `du_t3_core::Eval::__DttEvalOut` in `tcx`, compares the resulting `Ty<'tcx>`
//! values, and emits a structured [`DiagKind::AssertEqMismatch`] carrying the
//! exact untruncated `pretty_ty(tcx, norm)` `expected` and `found` terms.

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_middle::ty::{self, GenericArg, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt};
use rustc_span::Span;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::Program;

/// Check concrete `IsDefEq` obligations across local item `where`-clauses and
/// local function bodies.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for item_id in tcx.hir_crate_items(()).free_items() {
        let local_did = item_id.owner_id.def_id;
        let def_id = local_did.to_def_id();
        if prog.modules.contains_key(&def_id) {
            continue;
        }
        check_item_predicates(tcx, prog, def_id, sink);
    }

    for body_owner in tcx.hir_body_owners() {
        check_body_calls(tcx, prog, body_owner, sink);
    }
}

/// Check concrete `L: IsDefEq<R>` predicates written directly on a local item.
fn check_item_predicates<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    def_id: DefId,
    sink: &DiagSink,
) {
    let env = compat::explicit_param_env(tcx, def_id);
    for (clause, span) in compat::explicit_predicates_of(tcx, def_id) {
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
        check_def_eq_pair(tcx, prog, env, lhs, rhs, span, sink);
    }
}

/// Walk one local HIR body looking for calls to generic functions carrying
/// `L: IsDefEq<R>` bounds (such as `assert_defeq::<L, R>()`).
fn check_body_calls<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    body_owner: LocalDefId,
    sink: &DiagSink,
) {
    let body = tcx.hir_body_owned_by(body_owner);
    let env = compat::explicit_param_env(tcx, body_owner.to_def_id());
    let mut visitor = DefEqCallVisitor {
        tcx,
        prog,
        env,
        sink,
    };
    visitor.visit_body(body);
}

/// HIR visitor discovering generic function calls bounded by `IsDefEq`.
struct DefEqCallVisitor<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    prog: &'a Program<'tcx>,
    env: ParamEnv<'tcx>,
    sink: &'a DiagSink,
}

impl<'a, 'tcx> DefEqCallVisitor<'a, 'tcx> {
    /// Inspect a resolved function path expression (e.g. `assert_defeq::<L, R>`)
    /// and verify any concrete `IsDefEq` obligations on the callee.
    fn check_callee_path(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>, call_span: Span) {
        let rustc_hir::ExprKind::Path(rustc_hir::QPath::Resolved(None, path)) = expr.kind else {
            return;
        };
        let Res::Def(DefKind::Fn | DefKind::AssocFn, callee_did) = path.res else {
            return;
        };
        let is_def_eq_preds: Vec<ty::Clause<'tcx>> = compat::predicates_of(self.tcx, callee_did)
            .into_iter()
            .filter_map(|(clause, _)| {
                let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                    return None;
                };
                (tp.def_id() == self.prog.kernel.is_def_eq).then_some(clause)
            })
            .collect();
        if is_def_eq_preds.is_empty() {
            return;
        }

        let Some(last_seg) = path.segments.last() else {
            return;
        };
        let Some(hir_args) = last_seg.args else {
            return;
        };
        let generics = self.tcx.generics_of(callee_did);
        if generics.parent.is_some() {
            return;
        }

        let mut lowered_args: Vec<GenericArg<'tcx>> = Vec::with_capacity(generics.own_params.len());
        let mut hir_iter = hir_args.args.iter();
        for param in &generics.own_params {
            match param.kind {
                ty::GenericParamDefKind::Lifetime => {
                    lowered_args.push(GenericArg::from(self.tcx.lifetimes.re_erased));
                    if let Some(rustc_hir::GenericArg::Lifetime(_)) = hir_iter.clone().next() {
                        let _ = hir_iter.next();
                    }
                }
                ty::GenericParamDefKind::Type { .. } => {
                    let Some(rustc_hir::GenericArg::Type(hir_ty)) = hir_iter.next() else {
                        return;
                    };
                    let Some(ty) = compat::lower_hir_ty(self.tcx, hir_ty.as_unambig_ty()) else {
                        return;
                    };
                    lowered_args.push(GenericArg::from(ty));
                }
                ty::GenericParamDefKind::Const { .. } => return,
            }
        }

        let args_ref = self.tcx.mk_args(&lowered_args);
        for clause in is_def_eq_preds {
            let inst = compat::instantiate_clause(self.tcx, clause, args_ref);
            let ty::ClauseKind::Trait(tp) = inst.kind().skip_binder() else {
                continue;
            };
            let lhs = tp.self_ty();
            let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
                continue;
            };
            check_def_eq_pair(self.tcx, self.prog, self.env, lhs, rhs, call_span, self.sink);
        }
    }
}

impl<'a, 'tcx> Visitor<'tcx> for DefEqCallVisitor<'a, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>) {
        if let rustc_hir::ExprKind::Call(callee, _) = expr.kind {
            self.check_callee_path(callee, expr.span);
        }
        intravisit::walk_expr(self, expr);
    }
}

/// Whether `ty` still contains an unnormalized projection or alias anywhere inside.
fn has_unresolved_alias<'tcx>(ty: Ty<'tcx>) -> bool {
    if compat::as_projection(ty).is_some() {
        return true;
    }
    match ty.kind() {
        TyKind::Adt(_, args) | TyKind::Alias(_, ty::AliasTy { args, .. }) => {
            args.types().any(has_unresolved_alias)
        }
        TyKind::Tuple(tys) => tys.iter().any(has_unresolved_alias),
        _ => false,
    }
}

/// Normalize `lhs` and `rhs` via `Eval::__DttEvalOut` in `tcx` and report a
/// structured [`DiagKind::AssertEqMismatch`] whenever both reduce to distinct
/// concrete normal forms.
fn check_def_eq_pair<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    env: ParamEnv<'tcx>,
    lhs: Ty<'tcx>,
    rhs: Ty<'tcx>,
    span: Span,
    sink: &DiagSink,
) {
    if lhs.has_param() || rhs.has_param() || lhs.references_error() || rhs.references_error() {
        return;
    }
    let Some(lhs_norm) = compat::eval_normalize(tcx, prog.kernel.eval_out_assoc, env, lhs) else {
        return;
    };
    let Some(rhs_norm) = compat::eval_normalize(tcx, prog.kernel.eval_out_assoc, env, rhs) else {
        return;
    };
    if has_unresolved_alias(lhs_norm) || has_unresolved_alias(rhs_norm) {
        return;
    }
    if lhs_norm == rhs_norm {
        return;
    }

    let expected = pretty::pretty_ty(tcx, rhs_norm);
    let found = pretty::pretty_ty(tcx, lhs_norm);
    let message = format!(
        "[dtt] definitional equality failed: expected `{expected}`, found `{found}`"
    );
    let note = "the normalized LHS and RHS under `Eval::__DttEvalOut` are not equal";

    let mut err = tcx.dcx().struct_span_err(span, message.clone());
    err.note(note);
    err.emit();

    sink.push(
        DttDiagnostic::error(DiagKind::AssertEqMismatch, message)
            .with_span(diag::span_info(tcx.sess.source_map(), span))
            .with_expected(expected)
            .with_found(found)
            .with_notes(vec![note.to_string()]),
    );
}
