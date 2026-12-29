//! Phase 2B — External DTT site validation.
//!
//! Walks local user HIR outside generated `Program` modules, lowers concrete
//! HIR types, and validates every concrete lowered DTT application against the
//! callee's declared signature predicates using trait-system `DefId` tables and
//! rustc's solver. Diagnostics render only surface names and types.

use std::collections::HashSet;

use rustc_hir::def_id::DefId;
use rustc_hir::intravisit::{self, Visitor};
use rustc_middle::ty::{
    self, GenericArg, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt,
};
use rustc_span::Span;

use crate::compat::{self, CheckVerdict};
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{DomainId, ExprKind, Program};

/// Whether `def_id` belongs to macro-generated DTT lowering or surface aliases.
pub(crate) fn is_generated_def(tcx: TyCtxt<'_>, prog: &Program<'_>, def_id: DefId) -> bool {
    if prog.modules.contains_key(&def_id) {
        return true;
    }
    let mut cur = tcx.opt_parent(def_id);
    while let Some(parent) = cur {
        if prog.modules.contains_key(&parent) {
            return true;
        }
        cur = tcx.opt_parent(parent);
    }
    for zfn in prog.zfns.values() {
        if zfn.surface_alias == Some(def_id)
            || zfn.app_struct == Some(def_id)
            || zfn.as_term == def_id
        {
            return true;
        }
    }
    for att in prog.attachments.values() {
        if att.lambda_def == def_id || att.iface_impl == def_id {
            return true;
        }
    }
    false
}

/// Entry point: validate concrete DTT applications in all local user items.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    check_attachments(tcx, prog, sink);
    let mut checker = SiteChecker {
        tcx,
        prog,
        sink,
        seen: HashSet::new(),
    };
    let items = tcx.hir_crate_items(());
    for item_id in items.free_items() {
        let def_id = item_id.owner_id.to_def_id();
        if is_generated_def(tcx, prog, def_id) {
            continue;
        }
        let item = tcx.hir_item(item_id);
        checker.visit_item(item);
    }
    for item_id in items.impl_items() {
        let def_id = item_id.owner_id.to_def_id();
        if is_generated_def(tcx, prog, def_id) {
            continue;
        }
        let item = tcx.hir_impl_item(item_id);
        checker.visit_impl_item(item);
    }
    for item_id in items.trait_items() {
        let def_id = item_id.owner_id.to_def_id();
        if is_generated_def(tcx, prog, def_id) {
            continue;
        }
        let item = tcx.hir_trait_item(item_id);
        checker.visit_trait_item(item);
    }
}

/// Validate local `impl zfn` Pi attachments against their declared return type.
fn check_attachments<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for att in prog.attachments.values() {
        if !att.is_local {
            continue;
        }
        let Some(decl) = prog.decl_zfns.get(&att.sig_id) else {
            continue;
        };
        let iface_tr = compat::impl_trait_ref(tcx, att.iface_impl);
        let sig_path = pretty::clean_def_path(tcx, decl.id.0);
        let target_path = match att.target.as_zfn() {
            Some(zid) => pretty::clean_def_path(tcx, prog.zfn_display_def_id(zid)),
            None => pretty::clean_def_path(tcx, att.target.def_id()),
        };
        for (_, item_did, kind) in compat::assoc_items(tcx, decl.iface) {
            if !matches!(kind, ty::AssocKind::Type { .. }) {
                continue;
            }
            let Some((_, rhs_ty, _)) =
                compat::impl_assoc_type_by_def(tcx, att.iface_impl, item_did)
            else {
                continue;
            };
            let Some(found_ty) = crate::checks::syntactic_infer_type(tcx, prog, rhs_ty) else {
                continue;
            };
            let mut reported = false;
            for clause in tcx
                .item_bounds(item_did)
                .instantiate_identity()
                .skip_normalization()
                .iter()
            {
                let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
                    continue;
                };
                if !matches!(tp.polarity, ty::PredicatePolarity::Positive)
                    || tp.def_id() != prog.kernel.is_def_eq
                {
                    continue;
                }
                let Some(rhs_term) = tp.trait_ref.args.types().nth(1) else {
                    continue;
                };
                if let Some((idx_assoc, _)) = compat::as_projection(tp.self_ty()) {
                    let Some(&dom_id) = prog.intro_to_domain.get(&tcx.parent(idx_assoc)) else {
                        let Some((expected, found)) = attachment_return_mismatch(
                            tcx, prog, iface_tr, found_ty, rhs_term,
                        ) else {
                            continue;
                        };
                        let message = format!(
                            "[dtt] attachment `{sig_path}` for `{target_path}` expects return type `{expected}`, found `{found}`"
                        );
                        tcx.dcx().struct_span_err(att.span, message.clone()).emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::InferTypeMismatch, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), att.span))
                                .with_expected(expected)
                                .with_found(found),
                        );
                        reported = true;
                        break;
                    };
                    let Some(actual_idx) =
                        attachment_index_arg(tcx, prog, found_ty, dom_id, idx_assoc)
                    else {
                        continue;
                    };
                    if actual_idx == rhs_term {
                        continue;
                    }
                    let expected_rhs = pretty::pretty_ty_structural(tcx, prog, rhs_term);
                    let found_rhs = pretty::pretty_ty_structural(tcx, prog, actual_idx);
                    if expected_rhs == found_rhs {
                        continue;
                    }
                    if actual_idx.has_param() || rhs_term.has_param() {
                        let (TyKind::Adt(actual_adt, _), TyKind::Adt(expected_adt, _)) =
                            (actual_idx.kind(), rhs_term.kind())
                        else {
                            continue;
                        };
                        if actual_adt.did() == expected_adt.did() {
                            continue;
                        }
                    } else {
                        let pred_tr = ty::TraitRef::new(
                            tcx,
                            prog.kernel.is_def_eq,
                            [actual_idx, rhs_term],
                        );
                        let pred = tcx.mk_predicate(ty::Binder::dummy(
                            ty::PredicateKind::Clause(ty::ClauseKind::Trait(
                                ty::TraitPredicate {
                                    trait_ref: pred_tr,
                                    polarity: ty::PredicatePolarity::Positive,
                                },
                            )),
                        ));
                        if !matches!(
                            compat::check_predicate(tcx, ParamEnv::empty(), pred),
                            CheckVerdict::Unsatisfied
                        ) {
                            continue;
                        }
                    }
                    let idx_name = tcx.item_name(idx_assoc);
                    let expected = format!("{idx_name} = {expected_rhs}");
                    let found = format!("{idx_name} = {found_rhs}");
                    let message = format!(
                        "[dtt] attachment `{sig_path}` for `{target_path}` expects `{expected}`, found `{found}`"
                    );
                    tcx.dcx().struct_span_err(att.span, message.clone()).emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::AssertEqMismatch, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), att.span))
                            .with_expected(expected)
                            .with_found(found)
                            .with_notes(vec![
                                "definitional equality failed: the normalized terms are not equal"
                                    .to_string(),
                            ]),
                    );
                    reported = true;
                    break;
                }
                let Some((expected, found)) =
                    attachment_return_mismatch(tcx, prog, iface_tr, found_ty, rhs_term)
                else {
                    continue;
                };
                let message = format!(
                    "[dtt] attachment `{sig_path}` for `{target_path}` expects return type `{expected}`, found `{found}`"
                );
                tcx.dcx().struct_span_err(att.span, message.clone()).emit();
                sink.push(
                    DttDiagnostic::error(DiagKind::InferTypeMismatch, message)
                        .with_span(diag::span_info(tcx.sess.source_map(), att.span))
                        .with_expected(expected)
                        .with_found(found),
                );
                reported = true;
                break;
            }
            if reported {
                break;
            }
        }
    }
}

/// Resolve an `IsDefEq` return-bound clause on an attachment's `Apply` GAT
/// against the target's inferred return type, returning surface strings when a
/// concrete mismatch is found.
fn attachment_return_mismatch<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    iface_tr: ty::TraitRef<'tcx>,
    found_ty: Ty<'tcx>,
    rhs_term: Ty<'tcx>,
) -> Option<(String, String)> {
    let expected_ty = match rhs_term.kind() {
        TyKind::Param(p) => iface_tr
            .args
            .get(p.index as usize)
            .and_then(|a| a.as_type()),
        _ if !rhs_term.has_param() => Some(rhs_term),
        _ => None,
    }?;
    if expected_ty.has_param()
        || found_ty.has_param()
        || expected_ty.references_error()
        || found_ty.references_error()
    {
        return None;
    }
    let expected_norm =
        compat::normalize_ty(tcx, ParamEnv::empty(), expected_ty).unwrap_or(expected_ty);
    let found_norm =
        compat::normalize_ty(tcx, ParamEnv::empty(), found_ty).unwrap_or(found_ty);
    if expected_norm == found_norm {
        return None;
    }
    Some((
        pretty::pretty_ty_structural(tcx, prog, expected_norm),
        pretty::pretty_ty_structural(tcx, prog, found_norm),
    ))
}

/// Extract the index argument corresponding to `idx_assoc` from an attachment
/// target's inferred `Dom::AsType<..., Idx>` type.
fn attachment_index_arg<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    found_ty: Ty<'tcx>,
    dom_id: DomainId,
    idx_assoc: DefId,
) -> Option<Ty<'tcx>> {
    let dom = prog.domain(dom_id)?;
    let as_type_did = dom.as_type();
    let TyKind::Adt(adt, args) = found_ty.kind() else {
        return None;
    };
    if adt.did() != as_type_did {
        return None;
    }
    let intro_indices: Vec<DefId> = compat::assoc_items(tcx, dom.intro_trait())
        .into_iter()
        .filter(|(_, _, kind)| matches!(kind, ty::AssocKind::Type { .. }))
        .map(|(_, def_id, _)| def_id)
        .collect();
    let ordinal = intro_indices.iter().position(|&did| did == idx_assoc)?;
    let param_count = tcx.generics_of(as_type_did).own_params.len();
    let uniform_count = param_count.checked_sub(intro_indices.len())?;
    args.get(uniform_count + ordinal).and_then(|arg| arg.as_type())
}

/// HIR visitor lowering concrete type syntax and checking DTT applications.
struct SiteChecker<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    prog: &'a Program<'tcx>,
    sink: &'a DiagSink,
    seen: HashSet<(u32, u32, String)>,
}

impl<'a, 'tcx> SiteChecker<'a, 'tcx> {
    /// Whether a diagnostic at `span` with `message` was already emitted.
    fn note_seen(&mut self, span: Span, message: &str) -> bool {
        !self
            .seen
            .insert((span.lo().0, span.hi().0, message.to_string()))
    }

    /// Scan a lowered closed type and recurse into its component types.
    fn scan_ty(&mut self, ty: Ty<'tcx>, span: Span) {
        if ty.has_param() || ty.has_infer() || ty.references_error() || self.prog.ty_contains_hole(ty)
        {
            return;
        }
        match ty.kind() {
            TyKind::Adt(adt, args) => {
                self.check_adt_application(ty, adt.did(), *args, span);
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
            TyKind::FnPtr(sig, _) => {
                let sig = sig.skip_binder();
                for &input in sig.inputs() {
                    self.scan_ty(input, span);
                }
                self.scan_ty(sig.output(), span);
            }
            _ => {}
        }
    }

    /// Validate a concrete ADT application against its DTT signature predicates.
    fn check_adt_application(
        &mut self,
        ty: Ty<'tcx>,
        adt_did: DefId,
        args: &'tcx [GenericArg<'tcx>],
        span: Span,
    ) {
        if let Some(&zid) = self.prog.app_struct_to_zfn.get(&adt_did) {
            let Some(zfn) = self.prog.zfns.get(&zid) else {
                return;
            };
            let Some(impl_did) = zfn.normal_form_impl else {
                return;
            };
            let callee = pretty::clean_def_path(self.tcx, self.prog.zfn_display_def_id(zid));
            self.check_impl_predicates(ty, args, impl_did, &callee, span);
            return;
        }
        if let Some(ExprKind::PiApp(app)) = self.prog.exprs.get(&adt_did).map(|e| &e.kind) {
            let Some(decl) = self.prog.decl_zfns.get(&app.sig.mod_id) else {
                return;
            };
            let Some(impl_did) = decl.app_normal_form_impl else {
                return;
            };
            let callee = pretty::clean_def_path(self.tcx, adt_did);
            self.check_impl_predicates(ty, args, impl_did, &callee, span);
            return;
        }
        if let Some(&(zid, idx)) = self.prog.ctor_to_zenum.get(&adt_did) {
            let Some(zenum) = self.prog.zenums.get(&zid) else {
                return;
            };
            let Some(ctor) = zenum.ctors.get(idx) else {
                return;
            };
            let Some(impl_did) = ctor.normal_form_impl else {
                return;
            };
            let callee = format!(
                "{}::{}",
                pretty::clean_def_path(self.tcx, zid.0),
                ctor.name
            );
            self.check_impl_predicates(ty, args, impl_did, &callee, span);
            return;
        }
        for m in self.prog.matches.values() {
            if let Some(arm) = m
                .arms
                .iter()
                .find(|arm| arm.arm_struct == Some(adt_did))
            {
                if arm.eval_impl.is_none() {
                    let fn_path = pretty::clean_def_path(
                        self.tcx,
                        self.prog.zfn_display_def_id(m.root_fn),
                    );
                    let message = format!(
                        "[dtt] match arm `{}` in `{fn_path}` is impossible (`=> !`) and cannot be evaluated directly",
                        arm.name
                    );
                    if !self.note_seen(span, &message) {
                        self.tcx
                            .dcx()
                            .struct_span_err(span, message.clone())
                            .emit();
                        self.sink.push(
                            DttDiagnostic::error(DiagKind::CallMismatch, message)
                                .with_span(diag::span_info(
                                    self.tcx.sess.source_map(),
                                    span,
                                ))
                                .with_found(arm.name.to_string()),
                        );
                    }
                }
                return;
            }
        }
        if let Some(ExprKind::MatchArm(arm)) = self.prog.exprs.get(&adt_did).map(|e| &e.kind) {
            let arm_tr = ty::TraitRef::new(self.tcx, self.prog.kernel.has_eval_trait, [ty]);
            let pred = self.tcx.mk_predicate(ty::Binder::dummy(
                ty::PredicateKind::Clause(ty::ClauseKind::Trait(ty::TraitPredicate {
                    trait_ref: arm_tr,
                    polarity: ty::PredicatePolarity::Positive,
                })),
            ));
            if matches!(
                compat::check_predicate(self.tcx, ParamEnv::empty(), pred),
                CheckVerdict::Unsatisfied
            ) {
                let dom_path = self
                    .prog
                    .domain(arm.domain_id())
                    .map(|d| pretty::clean_def_path(self.tcx, d.mod_id()))
                    .unwrap_or_else(|| "domain".to_string());
                let message = format!(
                    "[dtt] match arm of `{dom_path}` is impossible (`=> !`) and cannot be evaluated directly"
                );
                if !self.note_seen(span, &message) {
                    self.tcx
                        .dcx()
                        .struct_span_err(span, message.clone())
                        .emit();
                    self.sink.push(
                        DttDiagnostic::error(DiagKind::CallMismatch, message)
                            .with_span(diag::span_info(self.tcx.sess.source_map(), span))
                            .with_found(dom_path),
                    );
                }
            }
            return;
        }
        if let Some(local) = adt_did.as_local() {
            if is_generated_def(self.tcx, self.prog, adt_did) {
                return;
            }
            let _ = local;
            let callee = pretty::clean_def_path(self.tcx, adt_did);
            self.check_impl_predicates(ty, args, adt_did, &callee, span);
        }
    }

    /// Instantiate `impl_did`'s explicit predicates with `args` and report the
    /// most informative surface mismatch.
    fn check_impl_predicates(
        &mut self,
        _ty: Ty<'tcx>,
        args: &'tcx [GenericArg<'tcx>],
        impl_did: DefId,
        callee: &str,
        span: Span,
    ) {
        let generics = self.tcx.generics_of(impl_did);
        if generics.count() != args.len() {
            return;
        }
        let args_ref = self.tcx.mk_args(args);
        let env = ParamEnv::empty();
        let sized_did = self.tcx.lang_items().sized_trait();
        let mut def_eq_failure = None;
        let mut bound_failure = None;
        let mut overflow = false;

        for (raw_clause, _raw_span) in compat::explicit_predicates_of(self.tcx, impl_did) {
            let inst_clause = compat::instantiate_clause(self.tcx, raw_clause, args_ref);
            let ty::ClauseKind::Trait(inst_tp) = inst_clause.kind().skip_binder() else {
                continue;
            };
            if !matches!(inst_tp.polarity, ty::PredicatePolarity::Positive) {
                continue;
            }
            if Some(inst_tp.def_id()) == sized_did {
                continue;
            }
            if !self.is_relevant_predicate(inst_tp.def_id()) {
                continue;
            }
            match compat::check_predicate(self.tcx, env, inst_clause.as_predicate()) {
                CheckVerdict::OkOrAmbig => {}
                CheckVerdict::Overflow => overflow = true,
                CheckVerdict::Unsatisfied => {
                    if inst_tp.def_id() == self.prog.kernel.is_def_eq {
                        if def_eq_failure.is_none() {
                            def_eq_failure = Some((raw_clause, inst_clause, inst_tp));
                        }
                    } else if bound_failure.is_none() {
                        bound_failure = Some((raw_clause, inst_clause, inst_tp));
                    }
                }
            }
        }

        if let Some((raw_clause, inst_clause, inst_tp)) = def_eq_failure {
            self.report_def_eq_failure(
                raw_clause,
                inst_clause,
                inst_tp,
                callee,
                span,
            );
        } else if let Some((raw_clause, inst_clause, inst_tp)) = bound_failure {
            self.report_bound_failure(
                raw_clause,
                inst_clause,
                inst_tp,
                callee,
                span,
            );
        } else if overflow {
            let message =
                format!("[dtt] trait-solver overflow while reducing call to `{callee}`");
            if !self.note_seen(span, &message) {
                self.tcx.dcx().struct_span_err(span, message.clone()).emit();
                self.sink.push(
                    DttDiagnostic::error(DiagKind::SolverOverflow, message)
                        .with_span(diag::span_info(self.tcx.sess.source_map(), span))
                        .with_found(callee.to_string()),
                );
            }
        }
    }

    /// Whether a predicate trait is a surface DTT constraint we can explain.
    fn is_relevant_predicate(&self, trait_did: DefId) -> bool {
        if trait_did == self.prog.kernel.is_def_eq
            || trait_did == self.prog.kernel.of_type
            || trait_did == self.prog.kernel.type_trait
            || trait_did == self.prog.kernel.expr_trait
        {
            return true;
        }
        if self.prog.domain_judgement_to_domain(trait_did).is_some()
            || self.prog.intro_to_domain.contains_key(&trait_did)
            || self.prog.canonical_to_domain.contains_key(&trait_did)
            || self.prog.term_to_domain.contains_key(&trait_did)
        {
            return true;
        }
        if let Some(parent) = self.tcx.opt_parent(trait_did) {
            if self.prog.modules.contains_key(&parent) {
                return false;
            }
        }
        true
    }

    /// Report a concrete `IsDefEq` failure on a DTT application.
    fn report_def_eq_failure(
        &mut self,
        _raw_clause: ty::Clause<'tcx>,
        _inst_clause: ty::Clause<'tcx>,
        inst_tp: ty::TraitPredicate<'tcx>,
        callee: &str,
        span: Span,
    ) {
        let lhs = inst_tp.self_ty();
        let Some(rhs) = inst_tp.trait_ref.args.types().nth(1) else {
            return;
        };
        let env = ParamEnv::empty();
        let lhs_norm = compat::eval_normalize(self.tcx, self.prog.kernel.nf_assoc, env, lhs)
            .or_else(|| compat::normalize_ty(self.tcx, env, lhs))
            .unwrap_or(lhs);
        let rhs_norm = compat::normalize_ty(self.tcx, env, rhs)
            .or_else(|| {
                compat::eval_normalize(self.tcx, self.prog.kernel.nf_assoc, env, rhs)
            })
            .unwrap_or(rhs);
        let found = pretty::pretty_ty_structural(self.tcx, self.prog, lhs_norm);
        let expected_rhs = pretty::pretty_ty_structural(self.tcx, self.prog, rhs_norm);
        let index_label = self.index_projection_label(lhs);
        let expected = match index_label {
            Some(label) => format!("{label} = {expected_rhs}"),
            None => expected_rhs,
        };
        let origin = self.def_eq_origin(lhs);
        let origin_suffix = origin
            .map(|ty| {
                format!(
                    " from `{}`",
                    pretty::pretty_ty_structural(self.tcx, self.prog, ty)
                )
            })
            .unwrap_or_default();
        let message = format!(
            "[dtt] call to `{callee}` expects `{expected}`, found `{found}`{origin_suffix}"
        );
        if self.note_seen(span, &message) {
            return;
        }
        let note = "definitional equality failed: the normalized terms are not equal";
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

    /// Report a non-equality surface bound failure on a DTT application.
    fn report_bound_failure(
        &mut self,
        raw_clause: ty::Clause<'tcx>,
        _inst_clause: ty::Clause<'tcx>,
        inst_tp: ty::TraitPredicate<'tcx>,
        callee: &str,
        span: Span,
    ) {
        let Some(expected_bound) =
            self.surface_bound(inst_tp.trait_ref)
        else {
            let message = format!(
                "[dtt] call to `{callee}` does not satisfy its DTT signature for these arguments"
            );
            if self.note_seen(span, &message) {
                return;
            }
            self.tcx.dcx().struct_span_err(span, message.clone()).emit();
            self.sink.push(
                DttDiagnostic::error(DiagKind::CallMismatch, message)
                    .with_span(diag::span_info(self.tcx.sess.source_map(), span))
                    .with_found(callee.to_string()),
            );
            return;
        };
        let found = pretty::pretty_ty_structural(self.tcx, self.prog, inst_tp.self_ty());
        let param_label = raw_param_label(raw_clause);
        let expected = match param_label {
            Some(name) => format!("{name}: {expected_bound}"),
            None => expected_bound,
        };
        let message = format!(
            "[dtt] call to `{callee}` expects `{expected}`, found `{found}`"
        );
        if self.note_seen(span, &message) {
            return;
        }
        self.tcx.dcx().struct_span_err(span, message.clone()).emit();
        self.sink.push(
            DttDiagnostic::error(DiagKind::CallMismatch, message)
                .with_span(diag::span_info(self.tcx.sess.source_map(), span))
                .with_expected(expected)
                .with_found(found),
        );
    }

    /// If `ty` projects a domain `Intro` index, return `"IndexName"`.
    fn index_projection_label(&self, ty: Ty<'tcx>) -> Option<String> {
        let (assoc_did, _) = compat::as_projection(ty)?;
        let trait_did = self.tcx.parent(assoc_did);
        if self.prog.intro_to_domain.contains_key(&trait_did) {
            Some(self.tcx.item_name(assoc_did).as_str().to_string())
        } else {
            None
        }
    }

    /// Extract the surface sub-term whose index projection participates in a
    /// failed equality obligation (for example the `VNil` argument).
    fn def_eq_origin(&self, lhs: Ty<'tcx>) -> Option<Ty<'tcx>> {
        let (_, inner_self) = compat::as_projection(lhs)?;
        let stripped = self.strip_nf_projection(inner_self);
        (stripped != inner_self).then_some(stripped)
    }

    /// Recursively strip `<X as HasEval>::__NF` wrappers from `ty`.
    fn strip_nf_projection(&self, ty: Ty<'tcx>) -> Ty<'tcx> {
        if let Some((did, inner)) = compat::as_projection(ty) {
            if did == self.prog.kernel.nf_assoc {
                return self.strip_nf_projection(inner);
            }
        }
        ty
    }

    /// Render a surface DTT bound, or `None` for an opaque internal trait.
    fn surface_bound(&self, tr: ty::TraitRef<'tcx>) -> Option<String> {
        if let Some(dom_id) = self.prog.domain_judgement_to_domain(tr.def_id) {
            let dom_path = self.domain_path(dom_id)?;
            let args = render_surface_args(self.tcx, self.prog, &tr.args.as_slice()[1..]);
            return Some(if args.is_empty() {
                format!("{dom_path}::Value")
            } else {
                format!("{dom_path}::Value<{args}>")
            });
        }
        if tr.def_id == self.prog.kernel.of_type {
            let arg = tr.args.types().nth(1)?;
            return Some(format!(
                "OfType<{}>",
                pretty::pretty_ty_structural(self.tcx, self.prog, arg)
            ));
        }
        if tr.def_id == self.prog.kernel.type_trait {
            return Some("Type".to_string());
        }
        if tr.def_id == self.prog.kernel.expr_trait {
            return None;
        }
        if let Some(parent) = self.tcx.opt_parent(tr.def_id) {
            if self.prog.modules.contains_key(&parent) {
                return None;
            }
        }
        Some(pretty::pretty_trait_ref_structural(self.tcx, self.prog, tr))
    }

    /// Surface path for a domain ID.
    fn domain_path(&self, dom_id: DomainId) -> Option<String> {
        Some(pretty::clean_def_path(self.tcx, dom_id.def_id()))
    }
}

impl<'a, 'tcx> Visitor<'tcx> for SiteChecker<'a, 'tcx> {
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

/// Extract a parameter name from a source predicate whose subject is a
/// generic parameter.
fn raw_param_label<'tcx>(clause: ty::Clause<'tcx>) -> Option<String> {
    let ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() else {
        return None;
    };
    match tp.self_ty().kind() {
        TyKind::Param(param) => {
            let name = param.name.as_str();
            if name == "__Self" {
                Some("Self".to_string())
            } else {
                Some(name.to_string())
            }
        }
        _ => None,
    }
}

/// Render generic arguments structurally for surface bounds.
fn render_surface_args<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    args: &[GenericArg<'tcx>],
) -> String {
    let mut rendered = Vec::new();
    for arg in args {
        match arg.kind() {
            ty::GenericArgKind::Lifetime(_) => {}
            ty::GenericArgKind::Type(ty) => {
                rendered.push(pretty::pretty_ty_structural(tcx, prog, ty));
            }
            ty::GenericArgKind::Const(c) => rendered.push(c.to_string()),
        }
    }
    rendered.join(", ")
}
