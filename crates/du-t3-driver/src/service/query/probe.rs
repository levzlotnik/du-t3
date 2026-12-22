//! Synthetic probe-module evaluation and definitional-equality queries.

use std::collections::BTreeMap;
use std::path::PathBuf;

use rustc_middle::ty::{self, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt};
use rustc_span::source_map::SourceMap;

use crate::compat;
use crate::diag::{DiagSink, Severity};
use crate::pretty;
use crate::program::Program;
use crate::service::context::CrateContext;
use crate::service::types::{CheckEqResult, EvalResult};

use super::{
    clean_error, make_callbacks, probe_module, run_pass, QueryMode, QueryOutput,
};

/// Whether `expr` uses `du_t3::program!` surface-block syntax (`{ let ...; ... }`,
/// unbraced `let ...; ...`, `match ...`, leading `use ...;`, or an inline
/// `zstruct` literal containing `{`) and should therefore be lowered through a
/// synthetic `zfn` inside `du_t3::program!`.
fn is_surface_block(expr: &str) -> bool {
    let t = expr.trim();
    t.starts_with('{')
        || t.starts_with("let ")
        || t.starts_with("let\n")
        || t.starts_with("let\t")
        || t.starts_with("match ")
        || t.starts_with("match\n")
        || t.starts_with("match\t")
        || t.starts_with("use ")
        || t.starts_with("use\n")
        || t.starts_with("use\t")
        || t.contains('{')
}

/// Render import items into a probe-module body.
fn import_lines(imports: &[String]) -> String {
    let mut out = String::new();
    for import in imports {
        let trimmed = import.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("use ")
            || trimmed.starts_with("pub use ")
            || trimmed.starts_with("extern crate ")
            || trimmed.starts_with('#')
        {
            out.push_str(trimmed);
        } else {
            out.push_str("use ");
            out.push_str(trimmed);
            out.push(';');
        }
        out.push('\n');
    }
    out
}

/// Install a probe module by appending it to the crate root's overlay.
fn install_probe(
    ctx: &CrateContext,
    overlays: &mut BTreeMap<PathBuf, String>,
    probe: &str,
) {
    let canonical = std::fs::canonicalize(&ctx.root_src).unwrap_or_else(|_| ctx.root_src.clone());
    let base = overlays
        .get(&canonical)
        .cloned()
        .or_else(|| overlays.get(&ctx.root_src).cloned())
        .or_else(|| std::fs::read_to_string(&ctx.root_src).ok())
        .unwrap_or_default();
    let mut content = base;
    content.push_str(probe);
    overlays.insert(canonical, content);
}

/// Evaluate `expr` in the target crate's context.
pub(crate) fn eval(
    ctx: &CrateContext,
    overlays: &BTreeMap<PathBuf, String>,
    expr: &str,
    imports: &[String],
) -> Result<EvalResult, String> {
    let mut overlays = overlays.clone();
    let self_alias = format!("use crate as {};\n", ctx.crate_name);
    let probe = if is_surface_block(expr) {
        format!(
            "\n\n#[doc(hidden)]\n\
             #[allow(unused_imports, dead_code, non_snake_case, non_camel_case_types)]\n\
             mod __du_t3_query_probe {{\n\
                 use super::*;\n{}{}\
                 du_t3::setup!();\n\
                 du_t3::program! {{\n\
                     zfn __Eval<__U: Unit::Value>: HasEval {{\n\
                         {}\n\
                     }}\n\
                 }}\n\
                 pub type __Probe = Eval<__Eval<Unit::Tt>>;\n\
             }}\n",
            self_alias,
            import_lines(imports),
            expr
        )
    } else {
        format!(
            "\n\n#[doc(hidden)]\n\
             #[allow(unused_imports, dead_code, non_snake_case, non_camel_case_types)]\n\
             mod __du_t3_query_probe {{\n\
                 use super::*;\n{}{}\
                 pub type __Probe = {};\n\
             }}\n",
            self_alias,
            import_lines(imports),
            expr
        )
    };
    install_probe(ctx, &mut overlays, &probe);
    let sink = DiagSink::new();
    let (callbacks, _texts, output) = make_callbacks(
        ctx,
        QueryMode::Eval {
            expr: expr.to_string(),
            imports: imports.to_vec(),
        },
        overlays,
        sink,
    );
    let outcome = run_pass(ctx, callbacks)?;
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::Eval(mut result)) => {
            if !result.ok {
                let fallback = result
                    .error
                    .as_deref()
                    .unwrap_or("could not evaluate the expression")
                    .to_string();
                result.error = Some(if outcome.captured.is_empty() {
                    if let Some(msg) = outcome.panic {
                        format!("du-t3 query panicked inside the compiler pass: {msg}")
                    } else {
                        fallback
                    }
                } else {
                    clean_error(&outcome.captured, &fallback)
                });
            }
            Ok(result)
        }
        _ => {
            let fallback = "could not parse or resolve the expression";
            let message = if outcome.captured.is_empty() {
                if let Some(msg) = outcome.panic {
                    format!("du-t3 query panicked inside the compiler pass: {msg}")
                } else if outcome.fatal {
                    "compiler aborted with a fatal error before the expression could be evaluated"
                        .to_string()
                } else {
                    fallback.to_string()
                }
            } else {
                clean_error(&outcome.captured, fallback)
            };
            Ok(EvalResult {
                ok: false,
                input: expr.to_string(),
                normalized: None,
                inferred_type: None,
                error: Some(message),
            })
        }
    }
}

/// Decide definitional equality of `lhs` and `rhs`.
pub(crate) fn check_eq(
    ctx: &CrateContext,
    overlays: &BTreeMap<PathBuf, String>,
    lhs: &str,
    rhs: &str,
    imports: &[String],
) -> Result<CheckEqResult, String> {
    let mut overlays = overlays.clone();
    let probe = format!(
        "\n\n#[doc(hidden)]\n\
         #[allow(unused_imports, dead_code, non_snake_case, non_camel_case_types)]\n\
         mod __du_t3_query_probe {{\n\
             use super::*;\n\
             use crate as {};\n{}\
             pub type __Lhs = {};\n\
             pub type __Rhs = {};\n\
         }}\n",
        ctx.crate_name,
        import_lines(imports),
        lhs,
        rhs
    );
    install_probe(ctx, &mut overlays, &probe);
    let sink = DiagSink::new();
    let (callbacks, _texts, output) = make_callbacks(
        ctx,
        QueryMode::CheckEq {
            lhs: lhs.to_string(),
            rhs: rhs.to_string(),
            imports: imports.to_vec(),
        },
        overlays,
        sink,
    );
    let outcome = run_pass(ctx, callbacks)?;
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::CheckEq(mut result)) => {
            if !result.ok {
                let fallback = result
                    .error
                    .as_deref()
                    .unwrap_or("could not check equality")
                    .to_string();
                result.error = Some(if outcome.captured.is_empty() {
                    if let Some(msg) = outcome.panic {
                        format!("du-t3 query panicked inside the compiler pass: {msg}")
                    } else {
                        fallback
                    }
                } else {
                    clean_error(&outcome.captured, &fallback)
                });
            }
            Ok(result)
        }
        _ => {
            let fallback = "could not parse or resolve the equality operands";
            let message = if outcome.captured.is_empty() {
                if let Some(msg) = outcome.panic {
                    format!("du-t3 query panicked inside the compiler pass: {msg}")
                } else if outcome.fatal {
                    "compiler aborted with a fatal error before equality could be checked"
                        .to_string()
                } else {
                    fallback.to_string()
                }
            } else {
                clean_error(&outcome.captured, fallback)
            };
            Ok(CheckEqResult {
                ok: false,
                equal: false,
                lhs: lhs.to_string(),
                rhs: rhs.to_string(),
                lhs_normalized: None,
                rhs_normalized: None,
                error: Some(message),
                note: None,
            })
        }
    }
}

/// Build `<term as InferType>::Type` and normalize it in `param_env`, normalizing
/// `<Type as HasEval>::__NF` when `InferType::Type` remains a projection.
pub(crate) fn inferred_type_in<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ParamEnv<'tcx>,
    term: Ty<'tcx>,
) -> Option<String> {
    if let Some(syntactic) = crate::checks::syntactic_infer_type(tcx, prog, term) {
        if syntactic.references_error() {
            return None;
        }
        return Some(pretty::pretty_normal_ty(tcx, prog, param_env, syntactic));
    }
    let projection = compat::new_projection(tcx, prog.kernel.infer_type_assoc, term);
    let normalized = compat::normalize_ty_for_display(tcx, param_env, projection)?;
    if normalized.references_error() {
        return None;
    }
    if normalized != projection && compat::as_projection(normalized).is_none() {
        return Some(pretty::pretty_normal_ty(tcx, prog, param_env, normalized));
    }
    let eval_proj = compat::new_projection(tcx, prog.kernel.nf_assoc, normalized);
    if let Some(eval_norm) = compat::normalize_ty_for_display(tcx, param_env, eval_proj) {
        if !eval_norm.references_error()
            && eval_norm != eval_proj
            && compat::as_projection(eval_norm).is_none()
        {
            return Some(pretty::pretty_normal_ty(tcx, prog, param_env, eval_norm));
        }
    }
    Some(pretty::pretty_normal_ty(tcx, prog, param_env, normalized))
}

/// Build `<term as InferType>::Type` and normalize it in the empty env.
fn inferred_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    term: Ty<'tcx>,
) -> Option<String> {
    inferred_type_in(tcx, prog, ParamEnv::empty(), term)
}

/// Compute one `Eval` pass.
pub(super) fn eval_impl(tcx: TyCtxt<'_>, expr: &str, _imports: &[String]) -> EvalResult {
    let Some(module) = probe_module(tcx) else {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("could not locate the injected query probe module".to_string()),
        };
    };
    let Some((alias, _)) = compat::find_child(tcx, module, "__Probe") else {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("could not locate the injected `__Probe` alias".to_string()),
        };
    };
    let ty = compat::type_of(tcx, alias);
    if tcx.dcx().has_errors().is_some() || ty.references_error() {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("the expression did not resolve to a well-formed DTT type".to_string()),
        };
    }
    let Some(prog) = Program::collect(tcx) else {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("the du-t3 kernel crate `du_t3_core` is not linked".to_string()),
        };
    };
    let Some(normalized) =
        compat::eval_normalize(tcx, prog.kernel.nf_assoc, ParamEnv::empty(), ty)
    else {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some(
                "expression does not implement `HasEval` or failed to normalize".to_string(),
            ),
        };
    };
    if normalized.references_error() {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("evaluation produced an unresolved DTT type".to_string()),
        };
    }
    EvalResult {
        ok: true,
        input: expr.to_string(),
        normalized: Some(pretty::pretty_normal_ty(
            tcx,
            &prog,
            ParamEnv::empty(),
            normalized,
        )),
        inferred_type: inferred_type(tcx, &prog, normalized),
        error: None,
    }
}

/// Compute one `CheckEq` pass.
pub(super) fn check_eq_impl(
    tcx: TyCtxt<'_>,
    lhs: &str,
    rhs: &str,
    _imports: &[String],
) -> CheckEqResult {
    let mut result = CheckEqResult {
        ok: false,
        equal: false,
        lhs: lhs.to_string(),
        rhs: rhs.to_string(),
        lhs_normalized: None,
        rhs_normalized: None,
        error: None,
        note: None,
    };
    let Some(module) = probe_module(tcx) else {
        result.error = Some("could not locate the injected query probe module".to_string());
        return result;
    };
    let (Some((lhs_alias, _)), Some((rhs_alias, _))) = (
        compat::find_child(tcx, module, "__Lhs"),
        compat::find_child(tcx, module, "__Rhs"),
    ) else {
        result.error = Some("could not locate the injected equality aliases".to_string());
        return result;
    };
    let lhs_ty = compat::type_of(tcx, lhs_alias);
    let rhs_ty = compat::type_of(tcx, rhs_alias);
    if tcx.dcx().has_errors().is_some()
        || lhs_ty.references_error()
        || rhs_ty.references_error()
    {
        result.error = Some(
            "an equality operand did not resolve to a well-formed DTT type".to_string(),
        );
        return result;
    }
    let Some(prog) = Program::collect(tcx) else {
        result.error = Some("the du-t3 kernel crate `du_t3_core` is not linked".to_string());
        return result;
    };
    let Some(lhs_norm) =
        compat::eval_normalize(tcx, prog.kernel.nf_assoc, ParamEnv::empty(), lhs_ty)
    else {
        result.error = Some(
            "left-hand expression does not implement `HasEval` or failed to normalize".to_string(),
        );
        return result;
    };
    let Some(rhs_norm) =
        compat::eval_normalize(tcx, prog.kernel.nf_assoc, ParamEnv::empty(), rhs_ty)
    else {
        result.error = Some(
            "right-hand expression does not implement `HasEval` or failed to normalize".to_string(),
        );
        return result;
    };
    if lhs_norm.references_error() || rhs_norm.references_error() {
        result.error = Some("normalization produced an unresolved DTT type".to_string());
        return result;
    }
    let lhs_rendered = pretty::pretty_normal_ty(tcx, &prog, ParamEnv::empty(), lhs_norm);
    let rhs_rendered = pretty::pretty_normal_ty(tcx, &prog, ParamEnv::empty(), rhs_norm);
    result.lhs_normalized = Some(lhs_rendered.clone());
    result.rhs_normalized = Some(rhs_rendered.clone());

    let args = tcx.mk_args_from_iter(
        [
            ty::GenericArg::from(lhs_ty),
            ty::GenericArg::from(rhs_ty),
        ]
        .into_iter(),
    );
    let trait_ref = ty::TraitRef::new_from_args(tcx, prog.kernel.is_def_eq, args);
    let predicate = ty::Binder::dummy(ty::PredicateKind::Clause(ty::ClauseKind::Trait(
        ty::TraitPredicate {
            trait_ref,
            polarity: ty::PredicatePolarity::Positive,
        },
    )));
    match compat::check_predicate(tcx, ParamEnv::empty(), tcx.mk_predicate(predicate)) {
        compat::CheckVerdict::Unsatisfied => result.equal = false,
        compat::CheckVerdict::OkOrAmbig => result.equal = true,
        compat::CheckVerdict::Overflow => {
            result.error = Some("trait solver overflowed while checking IsDefEq".to_string());
            return result;
        }
    }
    if !result.equal && lhs_rendered == rhs_rendered {
        let zstruct_of = |ty: Ty<'_>| {
            let TyKind::Adt(adt, _) = ty.kind() else {
                return None;
            };
            prog.data_to_zstruct.get(&adt.did()).copied()
        };
        if let (Some(lhs_dom), Some(rhs_dom)) = (zstruct_of(lhs_norm), zstruct_of(rhs_norm)) {
            if lhs_dom == rhs_dom {
                result.note = Some(
                    "both expressions unfold to the same zstruct fields, but inline zstruct \
                     literals produce distinct nominal `Carrier` structs, so `IsDefEq` must \
                     compare field projections (`Dom::Field<Lhs>` vs `Dom::Field<Rhs>`) instead \
                     of whole carriers"
                        .to_string(),
                );
            }
        }
    }
    result.ok = true;
    result
}

/// Marker keeping `Severity` and `SourceMap` referenced in doc-level type space.
#[allow(dead_code)]
fn _probe_uses(_: Severity, _: &SourceMap) {}
