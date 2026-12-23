//! Full analysis, lightweight check, and hole-span query modes.

use std::collections::BTreeMap;

use rustc_hir::def_id::LOCAL_CRATE;
use rustc_middle::ty::TyCtxt;

use crate::checks;
use crate::diag::{self, DiagSink, DttDiagnostic, HoleInfoView, Severity};
use crate::pretty::clean_def_path;
use crate::program::Program;
use crate::service::context::CrateContext;
use crate::service::domain::{build_domain_details, build_search_entries};
use crate::service::extract::{
    build_definition_hovers, build_domains, build_goals, build_hole_binding_arms,
    build_inlay_hints, build_summary,
};
use crate::service::types::ProgramSummary;

use super::{
    failure_diagnostics, make_callbacks, run_pass, AnalysisOutput, HoleSpan, QueryMode,
    QueryOutput,
};

/// Lightweight check-pass output (no hover/goal/inlay/domain extraction).
#[derive(Clone, Debug)]
pub(crate) struct CheckAnalysis {
    /// Structured DTT diagnostics collected during the pass.
    pub(crate) diagnostics: Vec<DttDiagnostic>,
    /// Whether rustc recorded errors beyond classified DTT diagnostics.
    pub(crate) has_rustc_errors: bool,
    /// Captured raw compiler error texts.
    pub(crate) captured_errors: Vec<String>,
    /// Whether the crate passed every check (including the hole count).
    pub(crate) ok: bool,
    /// Local crate name.
    pub(crate) crate_name: String,
    /// Local named typed-hole keys and spans.
    pub(crate) hole_spans: Vec<HoleSpan>,
    /// Number of local named typed holes.
    pub(crate) hole_count: usize,
}

/// Speculative fill-validation analysis result.
#[derive(Clone, Debug)]
pub(crate) struct FillAnalysis {
    /// Non-hole diagnostics collected during the pass.
    pub(crate) diagnostics: Vec<DttDiagnostic>,
    /// Whether rustc recorded errors beyond classified DTT diagnostics.
    pub(crate) has_rustc_errors: bool,
    /// Captured raw compiler error texts.
    pub(crate) captured_errors: Vec<String>,
    /// Whether the speculative crate is error-free and hole-free.
    pub(crate) crate_ok: bool,
    /// Remaining named typed holes keyed by `"{fn_name}::{hole_name}"`.
    pub(crate) holes: BTreeMap<String, HoleInfoView>,
}

/// Compute one `FillAnalyze` pass.
pub(super) fn analyze_fill<'tcx>(tcx: TyCtxt<'tcx>, sink: &DiagSink) -> FillAnalysis {
    let crate_name = tcx.crate_name(LOCAL_CRATE).to_string();
    let Some(prog) = Program::collect(tcx) else {
        let diagnostics = sink.snapshot();
        let dtt_error_count = diagnostics
            .iter()
            .filter(|diag| diag.severity == Severity::Error)
            .count();
        let rustc_err_count = tcx.dcx().err_count();
        return FillAnalysis {
            diagnostics,
            has_rustc_errors: rustc_err_count > dtt_error_count,
            captured_errors: Vec::new(),
            crate_ok: rustc_err_count == 0 && dtt_error_count == 0,
            holes: BTreeMap::new(),
        };
    };
    let hole_views = checks::hole_views(tcx, &prog);
    crate::emitter::with_incidental_suppressed(|| {
        checks::run_all_for_fill(tcx, &prog, sink)
    });
    let summary = build_summary(tcx, &prog, &hole_views, &crate_name);
    let diagnostics = sink.snapshot();
    let dtt_error_count = diagnostics
        .iter()
        .filter(|diag| diag.severity == Severity::Error)
        .count();
    let rustc_err_count = tcx.dcx().err_count();
    let has_rustc_errors = rustc_err_count > dtt_error_count;
    FillAnalysis {
        diagnostics,
        has_rustc_errors,
        captured_errors: Vec::new(),
        crate_ok: rustc_err_count == 0 && dtt_error_count == 0 && summary.holes.is_empty(),
        holes: summary.holes,
    }
}

/// Run the fill-validation pass over `ctx`.
pub(crate) fn analyze_fill_crate(
    ctx: &CrateContext,
    overlays: &BTreeMap<std::path::PathBuf, String>,
) -> Result<FillAnalysis, String> {
    let sink = DiagSink::new();
    let sink_keep = sink.clone();
    let (callbacks, _texts, output) = make_callbacks(
        ctx,
        QueryMode::FillAnalyze,
        overlays.clone(),
        sink,
    );
    let outcome = run_pass(ctx, callbacks)?;
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::Fill(mut result)) => {
            let has_error = result
                .diagnostics
                .iter()
                .any(|diag| diag.severity == Severity::Error);
            result.has_rustc_errors = result.has_rustc_errors
                || (!outcome.success && !has_error && !outcome.captured.is_empty());
            result.captured_errors = outcome.captured;
            if result.diagnostics.is_empty() && !result.captured_errors.is_empty() {
                result.diagnostics = failure_diagnostics(
                    std::mem::take(&mut result.diagnostics),
                    &result.captured_errors,
                );
            }
            result.crate_ok = result.crate_ok && outcome.success && !has_error && !result.has_rustc_errors;
            Ok(result)
        }
        Some(_) => Err("unexpected query output".to_string()),
        None => {
            if let Some(msg) = outcome.panic {
                Err(format!("du-t3 query panicked inside the compiler pass: {msg}"))
            } else if !outcome.captured.is_empty() {
                let diagnostics = failure_diagnostics(sink_keep.snapshot(), &outcome.captured);
                Ok(FillAnalysis {
                    diagnostics,
                    has_rustc_errors: true,
                    captured_errors: outcome.captured,
                    crate_ok: false,
                    holes: BTreeMap::new(),
                })
            } else if outcome.fatal {
                Err("compiler aborted with a fatal error before fill validation ran".to_string())
            } else {
                Err("the fill-validation pass did not run".to_string())
            }
        }
    }
}

/// Update a check result after `rustc`'s `analysis` pass runs.
pub(super) fn check_result_after_analysis(
    result: &mut CheckAnalysis,
    diagnostics: Vec<DttDiagnostic>,
    dtt_error_count: usize,
    rustc_err_count: usize,
) {
    result.diagnostics = diagnostics;
    result.has_rustc_errors = rustc_err_count > dtt_error_count;
    result.ok = rustc_err_count == 0 && dtt_error_count == 0 && result.hole_count == 0;
}

/// Compute one full `Analyze` pass.
pub(super) fn analyze<'tcx>(tcx: TyCtxt<'tcx>, sink: &DiagSink) -> AnalysisOutput {
    let crate_name = tcx.crate_name(LOCAL_CRATE).to_string();
    let Some(prog) = Program::collect(tcx) else {
        let diagnostics = sink.snapshot();
        let dtt_error_count = diagnostics
            .iter()
            .filter(|diag| diag.severity == Severity::Error)
            .count();
        let rustc_err_count = tcx.dcx().err_count();
        return AnalysisOutput {
            summary: ProgramSummary {
                crate_name: crate_name.clone(),
                ..ProgramSummary::default()
            },
            diagnostics,
            ok: rustc_err_count == 0 && dtt_error_count == 0,
            has_rustc_errors: rustc_err_count > dtt_error_count,
            captured_errors: Vec::new(),
            domains: Vec::new(),
            hole_binding_arms: BTreeMap::new(),
            domain_details: Vec::new(),
            search_entries: Vec::new(),
            goals: Vec::new(),
            hovers: Vec::new(),
            inlay_hints: Vec::new(),
            crate_name,
        };
    };
    let hole_views = checks::hole_views(tcx, &prog);
    crate::emitter::with_incidental_suppressed(|| {
        checks::run_all_with_views(tcx, &prog, sink, &hole_views)
    });
    let summary = build_summary(tcx, &prog, &hole_views, &crate_name);
    let domains = build_domains(tcx, &prog);
    let hole_binding_arms = build_hole_binding_arms(tcx, &prog);
    let domain_details = build_domain_details(tcx, &prog);
    let search_entries = build_search_entries(tcx, &prog);
    let goals = build_goals(tcx, &prog, &hole_views);
    let mut hovers = build_definition_hovers(tcx, &prog, &hole_views);
    let inlay_hints = build_inlay_hints(tcx, &prog, &mut hovers);
    let diagnostics = sink.snapshot();
    let dtt_error_count = diagnostics
        .iter()
        .filter(|diag| diag.severity == Severity::Error)
        .count();
    let rustc_err_count = tcx.dcx().err_count();
    let has_rustc_errors = rustc_err_count > dtt_error_count;
    let ok = rustc_err_count == 0 && dtt_error_count == 0;
    AnalysisOutput {
        summary,
        diagnostics,
        ok,
        has_rustc_errors,
        captured_errors: Vec::new(),
        domains,
        hole_binding_arms,
        domain_details,
        search_entries,
        goals,
        hovers,
        inlay_hints,
        crate_name,
    }
}

/// Compute one lightweight `Check` pass.
pub(super) fn analyze_check<'tcx>(
    tcx: TyCtxt<'tcx>,
    sink: &DiagSink,
    include_holes: bool,
) -> CheckAnalysis {
    let crate_name = tcx.crate_name(LOCAL_CRATE).to_string();
    let program = if include_holes {
        Program::collect(tcx)
    } else {
        Program::collect_light(tcx)
    };
    let Some(prog) = program else {
        let diagnostics = sink.snapshot();
        let dtt_error_count = diagnostics
            .iter()
            .filter(|diag| diag.severity == Severity::Error)
            .count();
        let rustc_err_count = tcx.dcx().err_count();
        return CheckAnalysis {
            diagnostics,
            has_rustc_errors: rustc_err_count > dtt_error_count,
            captured_errors: Vec::new(),
            ok: rustc_err_count == 0 && dtt_error_count == 0,
            crate_name,
            hole_spans: Vec::new(),
            hole_count: 0,
        };
    };
    let spans = collect_hole_spans(tcx, &prog);
    let hole_count = spans.len();
    if include_holes {
        let hole_views = checks::hole_views(tcx, &prog);
        crate::emitter::with_incidental_suppressed(|| {
            checks::run_all_with_views(tcx, &prog, sink, &hole_views)
        });
    } else {
        let empty: BTreeMap<crate::program::HoleId, crate::diag::HoleInfoView> =
            BTreeMap::new();
        crate::emitter::with_incidental_suppressed(|| {
            checks::run_all_with_views(tcx, &prog, sink, &empty)
        });
    }
    let diagnostics = sink.snapshot();
    let dtt_error_count = diagnostics
        .iter()
        .filter(|diag| diag.severity == Severity::Error)
        .count();
    let rustc_err_count = tcx.dcx().err_count();
    let has_rustc_errors = rustc_err_count > dtt_error_count;
    let ok = rustc_err_count == 0 && dtt_error_count == 0 && hole_count == 0;
    CheckAnalysis {
        diagnostics,
        has_rustc_errors,
        captured_errors: Vec::new(),
        ok,
        crate_name,
        hole_spans: spans,
        hole_count,
    }
}

/// Resolve local named typed-hole keys and spans from `Program::holes`.
fn collect_hole_spans<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<HoleSpan> {
    let mut out = Vec::with_capacity(prog.local_holes.len());
    for &hid in &prog.local_holes {
        let Some(hole) = prog.holes.get(&hid) else {
            continue;
        };
        let owner = prog
            .zfns
            .get(&hole.owner_fn)
            .map(|zfn| clean_def_path(tcx, zfn.display_def_id()))
            .unwrap_or_else(|| clean_def_path(tcx, hole.owner_fn.0));
        let Some(span) = diag::span_info(tcx.sess.source_map(), hole.span) else {
            continue;
        };
        let name = hole.name.as_str().to_string();
        out.push(HoleSpan {
            key: format!("{owner}::{name}"),
            name,
            span,
        });
    }
    out
}

/// Compute one `HoleSpans` pass.
pub(super) fn hole_spans_impl(tcx: TyCtxt<'_>) -> Vec<HoleSpan> {
    let Some(prog) = Program::collect_light(tcx) else {
        return Vec::new();
    };
    collect_hole_spans(tcx, &prog)
}

/// Run the full analysis pass over `ctx`.
pub(crate) fn analyze_crate(
    ctx: &CrateContext,
    overlays: &BTreeMap<std::path::PathBuf, String>,
) -> Result<AnalysisOutput, String> {
    let sink = DiagSink::new();
    let sink_keep = sink.clone();
    let (callbacks, _texts, output) = make_callbacks(
        ctx,
        QueryMode::Analyze,
        overlays.clone(),
        sink,
    );
    let outcome = run_pass(ctx, callbacks)?;
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::Analyze(mut result)) => {
            let has_error = result
                .diagnostics
                .iter()
                .any(|diag| diag.severity == Severity::Error);
            result.has_rustc_errors = result.has_rustc_errors
                || (!outcome.success && !has_error && !outcome.captured.is_empty());
            result.captured_errors = outcome.captured;
            result.ok = result.ok && outcome.success && !has_error && !result.has_rustc_errors;
            Ok(result)
        }
        Some(_) => Err("unexpected query output".to_string()),
        None => {
            if let Some(msg) = outcome.panic {
                Err(format!("du-t3 query panicked inside the compiler pass: {msg}"))
            } else if !outcome.captured.is_empty() {
                let diagnostics = failure_diagnostics(sink_keep.snapshot(), &outcome.captured);
                Ok(AnalysisOutput {
                    summary: ProgramSummary {
                        crate_name: ctx.crate_name.clone(),
                        ..ProgramSummary::default()
                    },
                    diagnostics,
                    ok: false,
                    has_rustc_errors: true,
                    captured_errors: outcome.captured,
                    domains: Vec::new(),
                    hole_binding_arms: BTreeMap::new(),
                    domain_details: Vec::new(),
                    search_entries: Vec::new(),
                    goals: Vec::new(),
                    hovers: Vec::new(),
                    inlay_hints: Vec::new(),
                    crate_name: ctx.crate_name.clone(),
                })
            } else if outcome.fatal {
                Err("compiler aborted with a fatal error before the DTT analysis pass ran".to_string())
            } else {
                Err("the DTT analysis pass did not run".to_string())
            }
        }
    }
}

/// Run the lightweight check pass over `ctx`.
pub(crate) fn analyze_check_crate(
    ctx: &CrateContext,
    overlays: &BTreeMap<std::path::PathBuf, String>,
    include_holes: bool,
) -> Result<CheckAnalysis, String> {
    let sink = DiagSink::new();
    let sink_keep = sink.clone();
    let (callbacks, _texts, output) = make_callbacks(
        ctx,
        QueryMode::Check { include_holes },
        overlays.clone(),
        sink,
    );
    let outcome = run_pass(ctx, callbacks)?;
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::Check(mut result)) => {
            let has_error = result
                .diagnostics
                .iter()
                .any(|diag| diag.severity == Severity::Error);
            result.has_rustc_errors = result.has_rustc_errors
                || (!outcome.success && !has_error && !outcome.captured.is_empty());
            result.captured_errors = outcome.captured;
            if result.diagnostics.is_empty() && !result.captured_errors.is_empty() {
                result.diagnostics =
                    failure_diagnostics(std::mem::take(&mut result.diagnostics), &result.captured_errors);
            }
            result.ok = result.ok && outcome.success && !has_error && !result.has_rustc_errors;
            Ok(result)
        }
        Some(_) => Err("unexpected query output".to_string()),
        None => {
            if let Some(msg) = outcome.panic {
                Err(format!("du-t3 query panicked inside the compiler pass: {msg}"))
            } else if !outcome.captured.is_empty() {
                let diagnostics = failure_diagnostics(sink_keep.snapshot(), &outcome.captured);
                Ok(CheckAnalysis {
                    diagnostics,
                    has_rustc_errors: true,
                    captured_errors: outcome.captured,
                    ok: false,
                    crate_name: ctx.crate_name.clone(),
                    hole_spans: Vec::new(),
                    hole_count: 0,
                })
            } else if outcome.fatal {
                Err("compiler aborted with a fatal error before the DTT check pass ran".to_string())
            } else {
                Err("the DTT check pass did not run".to_string())
            }
        }
    }
}

/// Run the baseline hole-span pass, returning captured diagnostics on failure.
pub(crate) fn hole_spans(
    ctx: &CrateContext,
    overlays: &BTreeMap<std::path::PathBuf, String>,
) -> Result<Vec<HoleSpan>, Vec<DttDiagnostic>> {
    let sink = DiagSink::new();
    let sink_keep = sink.clone();
    let (callbacks, _texts, output) = make_callbacks(
        ctx,
        QueryMode::HoleSpans,
        overlays.clone(),
        sink,
    );
    let outcome = match run_pass(ctx, callbacks) {
        Ok(outcome) => outcome,
        Err(message) => {
            return Err(vec![DttDiagnostic::error(
                crate::diag::DiagKind::InferTypeMismatch,
                message,
            )]);
        }
    };
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::HoleSpans(spans)) => Ok(spans),
        Some(_) => Err(vec![DttDiagnostic::error(
            crate::diag::DiagKind::InferTypeMismatch,
            "unexpected query output",
        )]),
        None => {
            if let Some(msg) = outcome.panic {
                Err(vec![DttDiagnostic::error(
                    crate::diag::DiagKind::InferTypeMismatch,
                    format!("du-t3 query panicked inside the compiler pass: {msg}"),
                )])
            } else if !outcome.captured.is_empty() {
                Err(failure_diagnostics(sink_keep.snapshot(), &outcome.captured))
            } else if outcome.fatal {
                Err(vec![DttDiagnostic::error(
                    crate::diag::DiagKind::InferTypeMismatch,
                    "compiler aborted with a fatal error before hole spans were collected",
                )])
            } else {
                Err(vec![DttDiagnostic::error(
                    crate::diag::DiagKind::InferTypeMismatch,
                    "the hole-span pass did not run",
                )])
            }
        }
    }
}
