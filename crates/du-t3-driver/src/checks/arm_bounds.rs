//! Phase 2A, Check 2 — Constructor validity, arity, and strict match-arm
//! field bounds.
//!
//! Preempts rustc's `E0271`/`E0284` on `_match_k::Arm{Ctor}` `Input` /
//! `HasEval` impls AND closes the partial-arm gap.
//! Permits only:
//! 1. Exact declared constructor bounds (instantiated at the pattern args).
//! 2. The principled narrowing `OfType<Dom::AsType<Args...>>` →
//!    `Dom::Value<Args...>` (sound because Check 4 closes `InferType`).

use rustc_middle::ty::{self, GenericArgsRef, TyCtxt, TyKind};

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{DomainId, DomainRef, Program};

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
                        .any(|e_tr| trait_bound_allowed(tcx, prog, *w_tr, *e_tr));
                    if !allowed {
                        let param_name = tcx
                            .generics_of(input_impl)
                            .param_at(*param_idx as usize, tcx)
                            .name;
                        let written_str = pretty::pretty_trait_ref(tcx, prog, *w_tr);
                        let expected_str = if expected_for_param.is_empty() {
                            "<none>".to_string()
                        } else {
                            expected_for_param
                                .iter()
                                .map(|tr| pretty::pretty_trait_ref(tcx, prog, *tr))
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

    if expected.def_id == prog.kernel.type_check {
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

    if written.def_id == prog.kernel.type_check {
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
