//! Phase 2A, Check 1 — Match exhaustiveness & duplicate arms.
//!
//! Iterates [`Program::local_matches`] directly so every `_match_k` (top-level,
//! body-level expression match, or nested match) is checked exactly once.
//! Preempts rustc's `E0046` on `_match_k::Matcher` and `E0119` on conflicting
//! `Arm{Ctor}` computations with surface-framed diagnostics and paste-ready arm
//! skeletons.

use std::collections::HashSet;

use rustc_middle::ty::{
    Ty, TyCtxt, TyKind, TypeFoldable, TypeFolder, TypeSuperFoldable,
};
use rustc_span::Symbol;

use crate::compat;
use crate::diag::{self, DiagKind, DiagSink, DttDiagnostic};
use crate::pretty;
use crate::program::{CtorDef, DomainRef, Program};

/// Substitute the constructor coordinate parameters recorded in `substs`.
struct ParamSubstFolder<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    substs: &'a [(u32, Ty<'tcx>)],
}

impl<'tcx> TypeFolder<TyCtxt<'tcx>> for ParamSubstFolder<'_, 'tcx> {
    fn cx(&self) -> TyCtxt<'tcx> {
        self.tcx
    }

    fn fold_ty(&mut self, ty: Ty<'tcx>) -> Ty<'tcx> {
        if let TyKind::Param(param) = ty.kind() {
            if let Some((_, replacement)) = self
                .substs
                .iter()
                .find(|(index, _)| *index == param.index)
            {
                return *replacement;
            }
        }
        ty.super_fold_with(self)
    }
}

/// Apply coordinate parameter substitutions to a constructor predicate type.
fn apply_coord_substs<'tcx>(
    tcx: TyCtxt<'tcx>,
    ty: Ty<'tcx>,
    substs: &[(u32, Ty<'tcx>)],
) -> Ty<'tcx> {
    if substs.is_empty() {
        return ty;
    }
    ty.fold_with(&mut ParamSubstFolder { tcx, substs })
}

/// Format a paste-ready arm skeleton for a missing `zenum` constructor.
pub(crate) fn ctor_skeleton<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ctor: &CtorDef,
) -> String {
    ctor_skeleton_with_subst(tcx, prog, ctor, &[])
}

/// Format a paste-ready arm skeleton with the domain's leading coordinate
/// parameters instantiated according to `substs` (`param index -> Ty`).
pub(crate) fn ctor_skeleton_with_subst<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    ctor: &CtorDef,
    substs: &[(u32, Ty<'tcx>)],
) -> String {
    let sized_did = tcx.lang_items().sized_trait();
    let bounds_owner = ctor
        .normal_form_impl
        .or(ctor.infer_impl)
        .unwrap_or(ctor.def_id);
    let gens = tcx.generics_of(bounds_owner);
    let ctor_path = compat::clean_def_path(tcx, ctor.def_id);
    if gens.own_params.is_empty() {
        return format!("{ctor_path} => ...");
    }
    let preds = compat::predicates_of(tcx, bounds_owner);
    let mut parts = Vec::new();
    for (i, param) in gens.own_params.iter().enumerate() {
        if matches!(param.kind, rustc_middle::ty::GenericParamDefKind::Lifetime) {
            parts.push(format!("'{}", param.name));
        } else if i < ctor.coord_count {
            parts.push(param.name.as_str().to_string());
        } else {
            let mut bounds = Vec::new();
            for (clause, _) in &preds {
                if let rustc_middle::ty::ClauseKind::Trait(tp) = clause.kind().skip_binder() {
                    if let TyKind::Param(p) = tp.self_ty().kind() {
                        if p.index as usize == i {
                            if Some(tp.def_id()) == sized_did {
                                continue;
                            }
                            let display_did = prog
                                .value_to_domain
                                .get(&tp.def_id())
                                .and_then(|&dom_id| prog.domain(dom_id))
                                .map(|dom| dom.canonical_trait())
                                .unwrap_or(tp.def_id());
                            let tr_name = compat::clean_def_path(tcx, display_did);
                            let arg_tys: Vec<Ty<'tcx>> = tp
                                .trait_ref
                                .args
                                .types()
                                .skip(1)
                                .map(|t| apply_coord_substs(tcx, t, substs))
                                .collect();
                            let value_bound = (Some(tp.def_id()) == Some(prog.kernel.of_type))
                                .then(|| arg_tys.first().copied())
                                .flatten()
                                .and_then(|arg| {
                                    pretty::pretty_domain_value_of_as_type(tcx, prog, arg)
                                });
                            if let Some(rendered) = value_bound {
                                bounds.push(rendered);
                            } else {
                                let args: Vec<String> = arg_tys
                                    .iter()
                                    .map(|t| compat::format_dtt_ty(tcx, prog, *t))
                                    .collect();
                                if args.is_empty() {
                                    bounds.push(tr_name);
                                } else {
                                    bounds.push(format!("{tr_name}<{}>", args.join(", ")));
                                }
                            }
                        }
                    }
                }
            }
            if bounds.is_empty() {
                parts.push(format!("{}: ...", param.name));
            } else {
                parts.push(format!("{}: {}", param.name, bounds.join(" + ")));
            }
        }
    }
    format!("{ctor_path}<{}> => ...", parts.join(", "))
}

/// Check exhaustiveness and duplicate arms across all local `_match_k` modules.
pub fn check<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>, sink: &DiagSink) {
    for &match_id in &prog.local_matches {
        let Some(m) = prog.matches.get(&match_id) else {
            continue;
        };
        let Some(dom) = prog.domain(m.scrut_dom) else {
            continue;
        };

        let fn_name = compat::clean_def_path(tcx, prog.zfn_display_def_id(m.root_fn));
        let dom_name = compat::clean_def_path(tcx, dom.mod_id());
        let diag_span = if m.is_top_match {
            prog.zfns
                .get(&m.root_fn)
                .map(|z| z.span)
                .unwrap_or(m.span)
        } else {
            m.span
        };

        for dup in &m.duplicate_arms {
            let ctor_name = dup.name;
            let message = format!("[dtt] duplicate match arm for `{ctor_name}` in `{fn_name}`");
            let deterministic =
                "DTT clause-functions must be deterministic: each constructor may appear at most once";
            let mut err = tcx.dcx().struct_span_err(dup.span, message.clone());
            err.span_note(dup.first_span, format!("first `{ctor_name}` arm defined here"));
            err.note(deterministic);
            err.emit();
            sink.push(
                DttDiagnostic::error(DiagKind::DuplicateMatchArm, message)
                    .with_span(diag::span_info(tcx.sess.source_map(), dup.span))
                    .with_help(deterministic)
                    .with_notes(vec![format!("first `{ctor_name}` arm defined here")]),
            );
        }

        let seen: HashSet<Symbol> = m.arms.iter().map(|arm| arm.name).collect();

        match dom {
            DomainRef::Zenum(z) => {
                if !z.indices.is_empty() {
                    let missing_indices: Vec<&Symbol> = z
                        .indices
                        .iter()
                        .filter(|idx| !m.match_atbs.contains(idx))
                        .collect();
                    let missing_atbs: Vec<String> =
                        missing_indices.iter().map(|idx| format!("`{idx}`")).collect();
                    if !missing_atbs.is_empty() {
                        let example_atbs: Vec<String> = missing_indices
                            .iter()
                            .map(|idx| format!("{idx} = ..."))
                            .collect();
                        let message = format!(
                            "[dtt] match on indexed domain `{dom_name}` in `{fn_name}` must explicitly bind index {} via `{}`",
                            missing_atbs.join(", "),
                            example_atbs.join(", ")
                        );
                        let help = format!(
                            "write `{dom_name}::Value<..., {}>` in the `match ... as ...` scrutinee type",
                            example_atbs.join(", ")
                        );
                        let mut err = tcx.dcx().struct_span_err(diag_span, message.clone());
                        err.help(help.clone());
                        err.emit();
                        sink.push(
                            DttDiagnostic::error(DiagKind::MissingAtb, message)
                                .with_span(diag::span_info(tcx.sess.source_map(), diag_span))
                                .with_suggestion(
                                    "bind the missing index in the scrutinee type",
                                    format!(
                                        "{dom_name}::Value<..., {}>",
                                        example_atbs.join(", ")
                                    ),
                                )
                                .with_help(help)
                                .with_notes(missing_atbs.clone()),
                        );
                    }
                }

                let missing: Vec<&CtorDef> = z
                    .ctors
                    .iter()
                    .filter(|c| !seen.contains(&c.name))
                    .collect();
                if !missing.is_empty() {
                    let missing_names: Vec<String> =
                        missing.iter().map(|c| format!("`{}`", c.name)).collect();
                    let skeletons: Vec<String> =
                        missing.iter().map(|c| ctor_skeleton(tcx, prog, c)).collect();
                    let message = format!(
                        "[dtt] non-exhaustive match on `{dom_name}` in `{fn_name}`: missing {}",
                        missing_names.join(", ")
                    );
                    let help = format!(
                        "add the missing arm(s):\n    {}",
                        skeletons.join(",\n    ")
                    );
                    let mut err = tcx.dcx().struct_span_err(diag_span, message.clone());
                    err.help(help.clone());
                    err.emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::MissingMatchArm, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), diag_span))
                            .with_suggestion("add the missing arm(s)", skeletons.join(",\n    "))
                            .with_help(help)
                            .with_notes(missing_names.clone()),
                    );
                }
            }
            DomainRef::Zstruct(s) => {
                let data_name = tcx.item_name(s.data);
                let has_data_arm = m.arms.iter().any(|arm| {
                    arm.scrut_ty
                        .is_some_and(|st| matches!(st.kind(), TyKind::Adt(adt, _) if adt.did() == s.data))
                        || arm.name == data_name
                });
                if !has_data_arm {
                    let message = format!(
                        "[dtt] non-exhaustive match on `{dom_name}` in `{fn_name}`: missing `Data`"
                    );
                    let replacement =
                        format!("{dom_name}::Data<..., I: {dom_name}::Interface<...>> => ...");
                    let help = format!("add the `Data` arm: `{replacement}`");
                    let mut err = tcx.dcx().struct_span_err(diag_span, message.clone());
                    err.help(help.clone());
                    err.emit();
                    sink.push(
                        DttDiagnostic::error(DiagKind::MissingMatchArm, message)
                            .with_span(diag::span_info(tcx.sess.source_map(), diag_span))
                            .with_suggestion("add the missing `Data` arm", replacement)
                            .with_help(help),
                    );
                }
            }
            DomainRef::DeclZfn(_) => {}
        }
    }
}
