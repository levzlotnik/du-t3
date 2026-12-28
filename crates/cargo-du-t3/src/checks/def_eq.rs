//! Phase 2B — Real `tcx`-level `IsDefEq` definitional-equality check.
//!
//! Inspects local `fn` / `const` bodies (via HIR + [`compat::lower_hir_ty`],
//! without triggering body `typeck` diagnostics or rustc `.long-type-*.txt`
//! disk dumps) for concrete `L: IsDefEq<R>` call-site obligations on free
//! functions, trait associated functions, and inherent associated functions;
//! normalizes both sides directly through `du_t3_core::HasEval::__NF` in
//! `tcx`, compares the resulting `Ty<'tcx>` values, and emits a structured
//! [`DiagKind::AssertEqMismatch`] carrying the exact untruncated
//! `pretty_ty(tcx, norm)` `expected` and `found` terms.

use std::collections::HashSet;

use rustc_hir::def::{DefKind, Res};
use rustc_hir::def_id::{DefId, LocalDefId};
use rustc_hir::intravisit::{self, Visitor};
use rustc_middle::ty::{
    self, GenericArg, GenericArgsRef, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt,
};
use rustc_span::Span;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::Program;

/// Check concrete `IsDefEq` obligations in local bodies, item predicates, and
/// concrete ADT applications.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    let mut seen = HashSet::new();
    for body_owner in tcx.hir_body_owners() {
        check_body_calls(tcx, prog, body_owner, sink, &mut seen);
    }
    check_item_predicates(tcx, prog, sink, &mut seen);
}

/// Walk one local HIR body looking for calls to generic functions or associated
/// functions carrying `L: IsDefEq<R>` bounds (such as `assert_defeq::<L, R>()`).
fn check_body_calls<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    body_owner: LocalDefId,
    sink: &DiagSink,
    seen: &mut HashSet<(u32, u32, String)>,
) {
    let body = tcx.hir_body_owned_by(body_owner);
    let env = compat::param_env(tcx, body_owner.to_def_id());
    let match_ctx = tcx
        .opt_parent(body_owner.to_def_id())
        .and_then(|parent| prog.matches.get(&crate::program::MatchId(parent)))
        .map(|m| prog.zfn_display_def_id(m.root_fn));
    let prefer_arg_span = match_ctx.is_some();
    let mut visitor = DefEqCallVisitor {
        tcx,
        prog,
        env,
        sink,
        seen,
        match_ctx,
        prefer_arg_span,
    };
    visitor.visit_body(body);
}

/// HIR visitor discovering generic function and associated-function calls
/// bounded by `IsDefEq`.
struct DefEqCallVisitor<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    prog: &'a Program<'tcx>,
    env: ParamEnv<'tcx>,
    sink: &'a DiagSink,
    seen: &'a mut HashSet<(u32, u32, String)>,
    match_ctx: Option<DefId>,
    prefer_arg_span: bool,
}

impl<'a, 'tcx> DefEqCallVisitor<'a, 'tcx> {
    /// Collect all `L: IsDefEq<R>` predicates declared on `callee_did` (including
    /// any inherited from its enclosing trait or inherent `impl`).
    fn is_def_eq_predicates(&self, callee_did: DefId) -> Vec<ty::Clause<'tcx>> {
        compat::predicates_of(self.tcx, callee_did)
            .into_iter()
            .filter_map(|(clause, _)| {
                let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                    return None;
                };
                (tp.def_id() == self.prog.kernel.is_def_eq).then_some(clause)
            })
            .collect()
    }

    /// Instantiate every `IsDefEq` predicate on `callee_did` with `args_ref`
    /// and check every resulting concrete `(lhs, rhs)` pair.
    fn verify_callee_predicates(
        &mut self,
        preds: &[ty::Clause<'tcx>],
        args_ref: GenericArgsRef<'tcx>,
        call_span: Span,
    ) {
        for &clause in preds {
            let inst = compat::instantiate_clause(self.tcx, clause, args_ref);
            let ty::ClauseKind::Trait(tp) = inst.kind().skip_binder() else {
                continue;
            };
            let lhs = tp.self_ty();
            let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
                continue;
            };
            if (lhs.has_param() || rhs.has_param())
                && !lhs.references_error()
                && !rhs.references_error()
                && !self.prog.ty_contains_hole(lhs)
                && !self.prog.ty_contains_hole(rhs)
            {
                if self.match_ctx.is_some()
                    && matches!(
                        compat::check_predicate(self.tcx, self.env, inst.as_predicate()),
                        compat::CheckVerdict::Unsatisfied
                    )
                {
                    self.report_symbolic_def_eq(lhs, rhs, call_span);
                }
                continue;
            }
            check_def_eq_pair(
                self.tcx,
                self.prog,
                self.env,
                lhs,
                rhs,
                call_span,
                self.sink,
                self.seen,
            );
        }
    }

    /// Report a symbolic `IsDefEq` obligation proven unsatisfiable in the
    /// enclosing parameter environment (for example a false match index ATB).
    fn report_symbolic_def_eq(&mut self, lhs: Ty<'tcx>, rhs: Ty<'tcx>, span: Span) {
        let env = self.env;
        let lhs_stripped = strip_nf_projection(self.tcx, self.prog, lhs);
        let found_ty = self
            .env_is_def_eq_rhs(lhs)
            .or_else(|| self.env_is_def_eq_rhs(lhs_stripped))
            .or_else(|| compat::normalize_ty(self.tcx, env, lhs))
            .unwrap_or(lhs);
        let rhs_norm = compat::normalize_ty(self.tcx, env, rhs)
            .or_else(|| {
                compat::eval_normalize(self.tcx, self.prog.kernel.nf_assoc, env, rhs)
            })
            .unwrap_or(rhs);
        let expected_rhs = pretty::pretty_ty_structural(self.tcx, self.prog, rhs_norm);
        let found = pretty::pretty_ty_structural(self.tcx, self.prog, found_ty);
        let index_label = compat::as_projection(lhs).and_then(|(assoc_did, _)| {
            self.prog
                .intro_to_domain
                .contains_key(&self.tcx.parent(assoc_did))
                .then(|| self.tcx.item_name(assoc_did).as_str().to_string())
        });
        let expected = match index_label {
            Some(label) => format!("{label} = {expected_rhs}"),
            None => expected_rhs,
        };
        let context = self
            .match_ctx
            .map(|did| format!(" in `{}`", pretty::clean_def_path(self.tcx, did)))
            .unwrap_or_default();
        let message = format!(
            "[dtt] definitional equality failed{context}: expected `{expected}`, found `{found}`"
        );
        if !self.seen.insert((span.lo().0, span.hi().0, message.clone())) {
            return;
        }
        let note = "the normalized LHS and RHS are not equal";
        let mut err = self.tcx.dcx().struct_span_err(span, message.clone());
        err.note(note);
        err.emit();
        self.sink.push(
            DttDiagnostic::error(DiagKind::AssertEqMismatch, message)
                .with_span(diag::span_info(self.tcx.sess.source_map(), span))
                .with_expected(expected)
                .with_found(found)
                .with_notes(vec![note.to_string()]),
        );
    }

    /// Find the RHS of an `IsDefEq` clause in the current `ParamEnv` whose LHS
    /// matches `ty`.
    fn env_is_def_eq_rhs(&self, ty: Ty<'tcx>) -> Option<Ty<'tcx>> {
        for clause in self.env.caller_bounds().iter() {
            let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                continue;
            };
            if tp.def_id() == self.prog.kernel.is_def_eq && tp.self_ty() == ty {
                return tp.trait_ref.args.types().nth(1);
            }
        }
        None
    }

    /// Inspect a call target expression (`assert_defeq::<L, R>`,
    /// `<T as Trait<...>>::assoc::<...>`, `Checker::<...>::assoc::<...>`)
    /// and verify any concrete `IsDefEq` obligations on the callee.
    fn check_callee(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>, call_span: Span) {
        let rustc_hir::ExprKind::Path(qpath) = expr.kind else {
            return;
        };
        match qpath {
            rustc_hir::QPath::Resolved(qself, path) => {
                let Res::Def(DefKind::Fn | DefKind::AssocFn, callee_did) = path.res else {
                    return;
                };
                let preds = self.is_def_eq_predicates(callee_did);
                if preds.is_empty() {
                    return;
                }
                let Some(args_ref) = self.lower_resolved_args(callee_did, qself, path) else {
                    return;
                };
                self.verify_callee_predicates(&preds, args_ref, call_span);
            }
            rustc_hir::QPath::TypeRelative(qself, seg) => {
                self.check_type_relative_callee(qself, seg, call_span);
            }
        }
    }

    /// Lower the generic arguments of a `QPath::Resolved` free function or
    /// trait/inherent associated function call.
    fn lower_resolved_args(
        &self,
        callee_did: DefId,
        qself: Option<&'tcx rustc_hir::Ty<'tcx>>,
        path: &'tcx rustc_hir::Path<'tcx>,
    ) -> Option<GenericArgsRef<'tcx>> {
        let generics = self.tcx.generics_of(callee_did);
        let last_hir_args = path.segments.last().and_then(|s| s.args);
        let mut lowered: Vec<GenericArg<'tcx>> = Vec::with_capacity(generics.count());

        if let Some(parent_did) = generics.parent {
            let parent_gens = self.tcx.generics_of(parent_did);
            if parent_gens.parent.is_some() {
                return None;
            }
            match self.tcx.def_kind(parent_did) {
                DefKind::Trait => {
                    let self_param = &parent_gens.own_params[0];
                    let self_ty = qself
                        .and_then(|ty| compat::lower_hir_ty(self.tcx, ty))
                        .unwrap_or_else(|| {
                            Ty::new_param(self.tcx, self_param.index, self_param.name)
                        });
                    lowered.push(GenericArg::from(self_ty));
                    let parent_seg_args = path
                        .segments
                        .len()
                        .checked_sub(2)
                        .and_then(|idx| path.segments.get(idx))
                        .and_then(|s| s.args);
                    compat::append_hir_args(
                        self.tcx,
                        &parent_gens.own_params[1..],
                        parent_seg_args,
                        true,
                        &mut lowered,
                    )?;
                }
                DefKind::Impl { of_trait: false } => {
                    let recv_ty = qself.and_then(|ty| compat::lower_hir_ty(self.tcx, ty))?;
                    let parent_args =
                        compat::unify_inherent_impl_args(self.tcx, self.env, parent_did, recv_ty)?;
                    lowered.extend(parent_args);
                }
                _ => return None,
            }
        }

        compat::append_hir_args(
            self.tcx,
            &generics.own_params,
            last_hir_args,
            true,
            &mut lowered,
        )?;
        Some(self.tcx.mk_args(&lowered))
    }

    /// Resolve inherent associated-function calls written as
    /// `Type::<Args...>::assoc_fn::<FnArgs...>()` (`QPath::TypeRelative`)
    /// without invoking body `typeck`.
    fn check_type_relative_callee(
        &mut self,
        qself: &'tcx rustc_hir::Ty<'tcx>,
        seg: &'tcx rustc_hir::PathSegment<'tcx>,
        call_span: Span,
    ) {
        let Some(recv_ty) = compat::lower_hir_ty(self.tcx, qself) else {
            return;
        };
        let TyKind::Adt(adt, _) = recv_ty.kind() else {
            return;
        };
        for &impl_did in self.tcx.inherent_impls(adt.did()) {
            let Some((_, callee_did, _)) = compat::assoc_items(self.tcx, impl_did)
                .into_iter()
                .find(|(name, _, kind)| {
                    *name == seg.ident.name && matches!(kind, ty::AssocKind::Fn { .. })
                })
            else {
                continue;
            };
            let preds = self.is_def_eq_predicates(callee_did);
            if preds.is_empty() {
                continue;
            }
            let Some(mut lowered) =
                compat::unify_inherent_impl_args(self.tcx, self.env, impl_did, recv_ty)
            else {
                continue;
            };
            let generics = self.tcx.generics_of(callee_did);
            if compat::append_hir_args(self.tcx, &generics.own_params, seg.args, true, &mut lowered)
                .is_none()
            {
                continue;
            }
            self.verify_callee_predicates(&preds, self.tcx.mk_args(&lowered), call_span);
            break;
        }
    }
}

impl<'a, 'tcx> Visitor<'tcx> for DefEqCallVisitor<'a, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>) {
        if let rustc_hir::ExprKind::Call(callee, _) = expr.kind {
            let span = if self.prefer_arg_span {
                expr_type_arg_span(callee).unwrap_or(expr.span)
            } else {
                expr.span
            };
            self.check_callee(callee, span);
        }
        intravisit::walk_expr(self, expr);
    }
}

/// Span of the last explicit type argument on a direct call target path.
fn expr_type_arg_span(expr: &rustc_hir::Expr<'_>) -> Option<Span> {
    let rustc_hir::ExprKind::Path(rustc_hir::QPath::Resolved(_, path)) = expr.kind else {
        return None;
    };
    let args = path.segments.last()?.args?;
    args.args
        .iter()
        .rev()
        .find_map(|arg| match arg {
            rustc_hir::GenericArg::Type(ty) => Some(ty.span),
            _ => None,
        })
}

/// Recursively strip `<X as HasEval>::__NF` wrappers from `ty`.
fn strip_nf_projection<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ty: Ty<'tcx>,
) -> Ty<'tcx> {
    if let Some((did, inner)) = compat::as_projection(ty) {
        if did == prog.kernel.nf_assoc {
            return strip_nf_projection(tcx, prog, inner);
        }
    }
    ty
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

/// Normalize `lhs` and `rhs` via `HasEval::__NF` in `tcx` and report a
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
    seen: &mut HashSet<(u32, u32, String)>,
) {
    if lhs.has_param()
        || rhs.has_param()
        || lhs.references_error()
        || rhs.references_error()
        || prog.ty_contains_hole(lhs)
        || prog.ty_contains_hole(rhs)
    {
        return;
    }
    let Some(lhs_norm) = compat::eval_normalize(tcx, prog.kernel.nf_assoc, env, lhs) else {
        return;
    };
    let Some(rhs_norm) = compat::eval_normalize(tcx, prog.kernel.nf_assoc, env, rhs) else {
        return;
    };
    if has_unresolved_alias(lhs_norm) || has_unresolved_alias(rhs_norm) {
        return;
    }
    if lhs_norm == rhs_norm {
        return;
    }

    let expected = pretty::pretty_ty(tcx, prog, rhs_norm);
    let found = pretty::pretty_ty(tcx, prog, lhs_norm);
    let message = format!(
        "[dtt] definitional equality failed: expected `{expected}`, found `{found}`"
    );
    if !seen.insert((span.lo().0, span.hi().0, message.clone())) {
        return;
    }
    let note = "the normalized LHS and RHS are not equal";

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

/// Check concrete `IsDefEq` clauses declared on local items and on concrete
/// local ADT instantiations appearing in user type syntax.
fn check_item_predicates<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    sink: &DiagSink,
    seen: &mut HashSet<(u32, u32, String)>,
) {
    let items = tcx.hir_crate_items(());
    for owner in items.owners() {
        let def_id = owner.def_id.to_def_id();
        if matches!(tcx.def_kind(def_id), DefKind::Mod | DefKind::Use | DefKind::ExternCrate) {
            continue;
        }
        if crate::checks::is_generated_def(tcx, prog, def_id) {
            continue;
        }
        for (clause, clause_span) in compat::explicit_predicates_of(tcx, def_id) {
            let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                continue;
            };
            if !matches!(tp.polarity, ty::PredicatePolarity::Positive)
                || tp.def_id() != prog.kernel.is_def_eq
            {
                continue;
            }
            let lhs = tp.self_ty();
            let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
                continue;
            };
            check_def_eq_pair(
                tcx,
                prog,
                ParamEnv::empty(),
                lhs,
                rhs,
                clause_span,
                sink,
                seen,
            );
        }
    }

    let mut ty_visitor = DefEqTyVisitor {
        tcx,
        prog,
        sink,
        seen,
    };
    for item_id in items.free_items() {
        let def_id = item_id.owner_id.to_def_id();
        if crate::checks::is_generated_def(tcx, prog, def_id) {
            continue;
        }
        ty_visitor.visit_item(tcx.hir_item(item_id));
    }
    for item_id in items.impl_items() {
        let def_id = item_id.owner_id.to_def_id();
        if crate::checks::is_generated_def(tcx, prog, def_id) {
            continue;
        }
        ty_visitor.visit_impl_item(tcx.hir_impl_item(item_id));
    }
    for item_id in items.trait_items() {
        let def_id = item_id.owner_id.to_def_id();
        if crate::checks::is_generated_def(tcx, prog, def_id) {
            continue;
        }
        ty_visitor.visit_trait_item(tcx.hir_trait_item(item_id));
    }
}

/// HIR visitor instantiating predicates of concrete local ADT applications.
struct DefEqTyVisitor<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    prog: &'a Program<'tcx>,
    sink: &'a DiagSink,
    seen: &'a mut HashSet<(u32, u32, String)>,
}

impl<'a, 'tcx> DefEqTyVisitor<'a, 'tcx> {
    /// Recursively inspect a concrete lowered type for concrete `IsDefEq`
    /// clauses on local ADT definitions.
    fn scan_ty(&mut self, ty: Ty<'tcx>, span: Span) {
        if ty.has_param() || ty.has_infer() || ty.references_error() || self.prog.ty_contains_hole(ty)
        {
            return;
        }
        match ty.kind() {
            TyKind::Adt(adt, args) => {
                let did = adt.did();
                if did.as_local().is_some() && !crate::checks::is_generated_def(self.tcx, self.prog, did) {
                    self.check_adt_predicates(args, did, span);
                }
                for arg in *args {
                    if let Some(inner) = arg.as_type() {
                        self.scan_ty(inner, span);
                    }
                }
            }
            TyKind::Alias(_, alias) => {
                self.scan_ty(alias.self_ty(), span);
                for arg in alias.args {
                    if let Some(inner) = arg.as_type() {
                        self.scan_ty(inner, span);
                    }
                }
            }
            TyKind::Tuple(elems) => {
                for elem in *elems {
                    self.scan_ty(elem, span);
                }
            }
            TyKind::Slice(elem) | TyKind::Array(elem, _) => self.scan_ty(*elem, span),
            TyKind::Ref(_, elem, _) | TyKind::RawPtr(elem, _) => self.scan_ty(*elem, span),
            _ => {}
        }
    }

    /// Check concrete `IsDefEq` clauses from `adt_did`'s predicates at `args`.
    fn check_adt_predicates(
        &mut self,
        args: &'tcx [GenericArg<'tcx>],
        adt_did: DefId,
        span: Span,
    ) {
        let generics = self.tcx.generics_of(adt_did);
        if generics.count() != args.len() {
            return;
        }
        let args_ref = self.tcx.mk_args(args);
        for (clause, _) in compat::explicit_predicates_of(self.tcx, adt_did) {
            let inst = compat::instantiate_clause(self.tcx, clause, args_ref);
            let ty::ClauseKind::Trait(tp) = inst.kind().skip_binder() else {
                continue;
            };
            if !matches!(tp.polarity, ty::PredicatePolarity::Positive)
                || tp.def_id() != self.prog.kernel.is_def_eq
            {
                continue;
            }
            let lhs = tp.self_ty();
            let Some(rhs) = tp.trait_ref.args.types().nth(1) else {
                continue;
            };
            check_def_eq_pair(
                self.tcx,
                self.prog,
                ParamEnv::empty(),
                lhs,
                rhs,
                span,
                self.sink,
                self.seen,
            );
        }
    }
}

impl<'a, 'tcx> Visitor<'tcx> for DefEqTyVisitor<'a, 'tcx> {
    type NestedFilter = rustc_middle::hir::nested_filter::OnlyBodies;

    fn maybe_tcx(&mut self) -> Self::MaybeTyCtxt {
        self.tcx
    }

    fn visit_ty(&mut self, hir_ty: &'tcx rustc_hir::Ty<'tcx, rustc_hir::AmbigArg>) {
        if let Some(lowered) = compat::lower_hir_ty(self.tcx, hir_ty.as_unambig_ty()) {
            self.scan_ty(lowered, hir_ty.span);
            return;
        }
        intravisit::walk_ty(self, hir_ty);
    }
}
