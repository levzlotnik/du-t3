//! In-process `rustc_driver` query plumbing: worker-thread execution, silent
//! capturing emitters, overlay file loading, and structured fatal-error
//! handling shared by full analysis, fast checks, hole-span baselines, `eval`,
//! and `check_eq`.

use std::collections::BTreeMap;
use std::io;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rustc_driver::Compilation;
use rustc_errors::annotate_snippet_emitter_writer::AnnotateSnippetEmitter;
use rustc_errors::emitter::Emitter;
use rustc_errors::{DiagInner, Level};
use rustc_hir::def_id::{DefId, LOCAL_CRATE};
use rustc_interface::interface;
use rustc_middle::ty::TyCtxt;
use rustc_span::source_map::{FileLoader, RealFileLoader, SourceMap};

use crate::compat;
use crate::diag::{DiagKind, DiagSink, DttDiagnostic, Severity, SpanInfo};
use crate::output::{self, BufferState};
use crate::program::Program;

mod analyze;
mod probe;

pub(crate) use analyze::{
    analyze_check_crate, analyze_crate, analyze_fill_crate, hole_spans, CheckAnalysis,
    FillAnalysis,
};
use analyze::{
    analyze, analyze_check, analyze_fill, check_result_after_analysis, hole_spans_impl,
};
pub(crate) use probe::{check_eq, eval, inferred_type_in};
pub(crate) use super::span_match::{diagnostics_at, goal_at, same_file, span_contains};
use probe::{check_eq_impl, eval_impl};

/// One local named typed hole's identity and exact source span, resolved from
/// `Program::holes` without computing goals/suggestions.
#[derive(Clone, Debug)]
pub(crate) struct HoleSpan {
    /// Qualified hole key (`"{fn_name}::{hole_name}"`).
    pub(crate) key: String,
    /// Surface hole identifier.
    pub(crate) name: String,
    /// Exact span of `?name`.
    pub(crate) span: SpanInfo,
}

/// One paste-ready arm set for a domain, used by `suggest_arms`.
#[derive(Clone, Debug)]
pub(crate) struct DomainArms {
    /// Fully qualified domain name.
    pub(crate) domain: String,
    /// ATB index names of an indexed domain.
    pub(crate) indices: Vec<String>,
    /// Paste-ready arm skeletons.
    pub(crate) arms: Vec<String>,
    /// A skeleton scrutinee type.
    pub(crate) scrutinee_hint: Option<String>,
    /// A complete `match` snippet.
    pub(crate) snippet: String,
}

/// One recorded hover target, hit-tested by cursor position.
#[derive(Clone, Debug)]
pub(crate) struct HoverEntry {
    /// The source file of the target.
    pub(crate) file: String,
    /// 1-based first line of the target span.
    pub(crate) start_line: usize,
    /// 1-based first column of the target span.
    pub(crate) start_col: usize,
    /// 1-based last line of the target span.
    pub(crate) end_line: usize,
    /// 1-based last column of the target span.
    pub(crate) end_col: usize,
    /// The hover payload.
    pub(crate) info: super::types::HoverInfo,
}

impl HoverEntry {
    /// Build an entry from a span and its rendered payload, recording the span
    /// on the payload when the caller did not already supply one.
    pub(crate) fn new(span: SpanInfo, mut info: super::types::HoverInfo) -> Self {
        if info.span.is_none() {
            info.span = Some(span.clone());
        }
        Self {
            file: span.file,
            start_line: span.line,
            start_col: span.col,
            end_line: span.end_line.max(span.line),
            end_col: span.end_col.max(span.col),
            info,
        }
    }
}

/// One function's goal context, used by `inspect_goal`.
#[derive(Clone, Debug)]
pub(crate) struct GoalEntry {
    /// Source file of the function.
    pub(crate) file: String,
    /// 1-based first line of the function.
    pub(crate) start_line: usize,
    /// 1-based first column of the function on `start_line`.
    pub(crate) start_col: usize,
    /// 1-based last line of the function.
    pub(crate) end_line: usize,
    /// 1-based last column of the function on `end_line`.
    pub(crate) end_col: usize,
    /// Enclosing top-level function name.
    pub(crate) enclosing_fn: String,
    /// Declared return bound.
    pub(crate) return_bound: Option<String>,
    /// Ambient parameter bindings.
    pub(crate) ambient_bindings: Vec<super::types::AmbientBinding>,
    /// Nearest scrutinee domain.
    pub(crate) scrutinee_domain: Option<String>,
    /// Constructors still missing from the nearest match.
    pub(crate) missing_arms: Vec<String>,
    /// Named typed holes in the enclosing function.
    pub(crate) holes: BTreeMap<String, crate::diag::HoleInfoView>,
}

/// The full result of one analysis pass, cached by the service.
#[derive(Clone, Debug)]
pub(crate) struct AnalysisOutput {
    /// Discovered program summary.
    pub(crate) summary: super::types::ProgramSummary,
    /// Structured DTT diagnostics.
    pub(crate) diagnostics: Vec<DttDiagnostic>,
    /// Whether the crate passed every check.
    pub(crate) ok: bool,
    /// Whether `rustc`'s diagnostic context recorded any error during expansion
    /// or type checking (including unclassified syntax/resolution errors).
    pub(crate) has_rustc_errors: bool,
    /// Plain captured diagnostic text emitted during the pass.
    pub(crate) captured_errors: Vec<String>,
    /// Domain arm suggestions.
    pub(crate) domains: Vec<DomainArms>,
    /// Per-hole, per-binding specialized `zenum` arm skeletons.
    pub(crate) hole_binding_arms: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    /// Detailed local + upstream domains for `list_domain`.
    pub(crate) domain_details: Vec<super::types::DomainDetail>,
    /// Searchable local + upstream functions/constructors/signatures.
    pub(crate) search_entries: Vec<super::types::SearchEntry>,
    /// Function goal entries.
    pub(crate) goals: Vec<GoalEntry>,
    /// Recorded hover targets for definitions, `let` bindings, and returns.
    pub(crate) hovers: Vec<HoverEntry>,
    /// Inlay hints for reduced bindings and matching functions.
    pub(crate) inlay_hints: Vec<super::types::InlayHintInfo>,
    /// Local crate name.
    pub(crate) crate_name: String,
}

/// An in-memory file loader: real disk reads with explicit overrides.
struct OverlayFileLoader {
    base: RealFileLoader,
    overlays: BTreeMap<PathBuf, String>,
    current_dir: PathBuf,
}

impl OverlayFileLoader {
    /// Build a loader over `overlays`, resolving relative paths against
    /// `current_dir` (the project root, not the process working directory).
    fn new(overlays: BTreeMap<PathBuf, String>, current_dir: PathBuf) -> Self {
        Self {
            base: RealFileLoader,
            overlays,
            current_dir,
        }
    }

    /// Find an overlay for `path`, trying the exact key and its canonical form.
    fn overlay(&self, path: &Path) -> Option<&String> {
        if let Some(content) = self.overlays.get(path) {
            return Some(content);
        }
        let canonical = std::fs::canonicalize(path).ok()?;
        self.overlays.get(&canonical)
    }
}

impl FileLoader for OverlayFileLoader {
    fn file_exists(&self, path: &Path) -> bool {
        self.overlay(path).is_some() || self.base.file_exists(path)
    }

    fn read_file(&self, path: &Path) -> io::Result<String> {
        match self.overlay(path) {
            Some(content) => Ok(content.clone()),
            None => self.base.read_file(path),
        }
    }

    fn read_binary_file(&self, path: &Path) -> io::Result<Arc<[u8]>> {
        match self.overlay(path) {
            Some(content) => Ok(Arc::from(content.as_bytes())),
            None => self.base.read_binary_file(path),
        }
    }

    fn current_directory(&self) -> io::Result<PathBuf> {
        Ok(self.current_dir.clone())
    }
}

/// A silent emitter that records rendered error text for clean error returns.
struct TextCaptureEmitter {
    inner: AnnotateSnippetEmitter,
    buf: Arc<Mutex<Vec<u8>>>,
    texts: Arc<Mutex<Vec<String>>>,
}

impl TextCaptureEmitter {
    /// Wrap a capturing snippet emitter and share `buf` and `texts`.
    fn new(
        inner: AnnotateSnippetEmitter,
        buf: Arc<Mutex<Vec<u8>>>,
        texts: Arc<Mutex<Vec<String>>>,
    ) -> Self {
        Self { inner, buf, texts }
    }
}

impl Emitter for TextCaptureEmitter {
    fn emit_diagnostic(&mut self, diag: DiagInner) {
        let is_error = matches!(diag.level(), Level::Error | Level::Fatal | Level::Bug);
        {
            let mut guard = self
                .buf
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.clear();
        }
        self.inner.emit_diagnostic(diag);
        let rendered = {
            let mut guard = self
                .buf
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let bytes = std::mem::take(&mut *guard);
            String::from_utf8_lossy(&bytes).into_owned()
        };
        if is_error {
            let trimmed = rendered.trim();
            if !trimmed.is_empty() && !trimmed.starts_with("error: aborting due to") {
                let mut texts = self
                    .texts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                texts.push(trimmed.to_string());
            }
        }
    }

    fn supports_color(&self) -> bool {
        self.inner.supports_color()
    }

    fn should_show_explain(&self) -> bool {
        self.inner.should_show_explain()
    }

    fn source_map(&self) -> Option<&SourceMap> {
        self.inner.source_map()
    }
}

/// What one compiler pass should compute.
#[derive(Clone, Debug)]
pub(crate) enum QueryMode {
    /// Collect the full program summary, diagnostics, domains, goals, hovers.
    Analyze,
    /// Run checks only, optionally including typed-hole diagnostics.
    Check {
        /// Whether typed-hole views/diagnostics are included.
        include_holes: bool,
    },
    /// Run non-hole checks plus Phase 2B solver checks, keeping named holes
    /// silent for speculative fill validation.
    FillAnalyze,
    /// Resolve local named hole keys and spans from `Program::holes`.
    HoleSpans,
    /// Evaluate one expression.
    Eval {
        /// Expression text.
        expr: String,
        /// Extra imports.
        imports: Vec<String>,
    },
    /// Decide definitional equality of two expressions.
    CheckEq {
        /// Left-hand expression.
        lhs: String,
        /// Right-hand expression.
        rhs: String,
        /// Extra imports.
        imports: Vec<String>,
    },
}

/// What one compiler pass computed.
#[derive(Clone, Debug)]
pub(crate) enum QueryOutput {
    /// An analysis pass result.
    Analyze(AnalysisOutput),
    /// A lightweight check result.
    Check(CheckAnalysis),
    /// A fill-validation analysis result.
    Fill(FillAnalysis),
    /// Baseline hole span table.
    HoleSpans(Vec<HoleSpan>),
    /// An evaluation result.
    Eval(super::types::EvalResult),
    /// An equality result.
    CheckEq(super::types::CheckEqResult),
}

/// Callbacks driving one in-process query.
pub(crate) struct QueryCallbacks {
    mode: QueryMode,
    overlays: BTreeMap<PathBuf, String>,
    project_dir: PathBuf,
    sink: DiagSink,
    texts: Arc<Mutex<Vec<String>>>,
    output: Arc<Mutex<Option<QueryOutput>>>,
    panicked: Arc<Mutex<Option<String>>>,
    fatal: Arc<AtomicBool>,
    buffer: Arc<Mutex<BufferState>>,
}

/// Extract a printable message from a caught panic payload.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic payload".to_string()
    }
}

impl rustc_driver::Callbacks for QueryCallbacks {
    fn config(&mut self, config: &mut interface::Config) {
        config.file_loader = Some(Box::new(OverlayFileLoader::new(
            self.overlays.clone(),
            self.project_dir.clone(),
        )));
        let texts = self.texts.clone();
        let state = self.buffer.clone();
        config.psess_created = Some(Box::new(move |psess| {
            let sm = psess.clone_source_map();
            let buf = Arc::new(Mutex::new(Vec::new()));
            let inner = compat::make_capturing_snippet_emitter(sm.clone(), buf.clone());
            let capture = TextCaptureEmitter::new(inner, buf, texts.clone());
            let emitter = output::install_emitter(&state, Box::new(capture), Some(sm));
            psess.dcx().set_emitter(Box::new(emitter));
        }));
    }

    fn after_expansion<'tcx>(
        &mut self,
        _compiler: &interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> Compilation {
        if tcx.dcx().has_errors().is_some() {
            if let Some(prog) = Program::collect(tcx) {
                let spans = crate::checks::seal_privacy_spans(tcx, &prog);
                if !spans.is_empty() {
                    let dropped = output::drop_diagnostics_in_spans(&self.buffer, &spans);
                    if dropped > 0 && tcx.dcx().err_count() == dropped {
                        tcx.dcx().reset_err_count();
                    }
                }
            }
        }
        let mode = self.mode.clone();
        let sink = self.sink.clone();
        let computed = std::panic::catch_unwind(AssertUnwindSafe(|| compute(&mode, tcx, &sink)));
        let compilation = match computed {
            Ok(Some(output)) => {
                let run_analysis = match &output {
                    QueryOutput::Analyze(a) => a.ok,
                    QueryOutput::Check(c) => c.ok,
                    QueryOutput::Fill(f) => f.crate_ok,
                    _ => false,
                };
                let mut slot = self
                    .output
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *slot = Some(output);
                if run_analysis {
                    Compilation::Continue
                } else {
                    Compilation::Stop
                }
            }
            Ok(None) => Compilation::Stop,
            Err(payload) => {
                if payload.is::<rustc_errors::FatalErrorMarker>() {
                    self.fatal.store(true, Ordering::SeqCst);
                    std::panic::resume_unwind(payload);
                }
                let msg = panic_message(payload.as_ref());
                let mut slot = self
                    .panicked
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if slot.is_none() {
                    *slot = Some(msg);
                }
                Compilation::Stop
            }
        };
        output::flush_all(&self.buffer, tcx.dcx());
        compilation
    }

    fn after_analysis<'tcx>(
        &mut self,
        _compiler: &interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> Compilation {
        let diagnostics = self.sink.snapshot();
        let dtt_error_count = diagnostics
            .iter()
            .filter(|diag| diag.severity == Severity::Error)
            .count();
        let rustc_err_count = tcx.dcx().err_count();
        let mut slot = self
            .output
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match slot.as_mut() {
            Some(QueryOutput::Analyze(result)) => {
                result.diagnostics = diagnostics;
                result.has_rustc_errors = rustc_err_count > dtt_error_count;
                result.ok = rustc_err_count == 0 && dtt_error_count == 0;
            }
            Some(QueryOutput::Check(result)) => {
                check_result_after_analysis(
                    result,
                    diagnostics,
                    dtt_error_count,
                    rustc_err_count,
                );
            }
            Some(QueryOutput::Fill(result)) => {
                result.diagnostics = diagnostics;
                result.has_rustc_errors = rustc_err_count > dtt_error_count;
                result.crate_ok = rustc_err_count == 0
                    && dtt_error_count == 0
                    && result.holes.is_empty();
            }
            _ => {}
        }
        Compilation::Stop
    }
}

/// Dispatch one query mode against `tcx`.
fn compute<'tcx>(
    mode: &QueryMode,
    tcx: TyCtxt<'tcx>,
    sink: &DiagSink,
) -> Option<QueryOutput> {
    match mode {
        QueryMode::Analyze => Some(QueryOutput::Analyze(analyze(tcx, sink))),
        QueryMode::Check { include_holes } => {
            Some(QueryOutput::Check(analyze_check(tcx, sink, *include_holes)))
        }
        QueryMode::FillAnalyze => Some(QueryOutput::Fill(analyze_fill(tcx, sink))),
        QueryMode::HoleSpans => Some(QueryOutput::HoleSpans(hole_spans_impl(tcx))),
        QueryMode::Eval { expr, imports } => {
            Some(QueryOutput::Eval(eval_impl(tcx, expr, imports)))
        }
        QueryMode::CheckEq { lhs, rhs, imports } => Some(QueryOutput::CheckEq(
            check_eq_impl(tcx, lhs, rhs, imports),
        )),
    }
}

/// Outcome of one full compiler pass.
pub(crate) struct PassOutcome {
    /// Whether `rustc_driver` completed without aborting on errors.
    pub(crate) success: bool,
    /// Captured rendered error texts.
    pub(crate) captured: Vec<String>,
    /// Actual unexpected Rust panic message, if any.
    pub(crate) panic: Option<String>,
    /// Whether a compiler `FatalError` aborted the pass.
    pub(crate) fatal: bool,
}

/// Run one compiler pass on a fresh 16 MB worker thread.
pub(crate) fn run_pass(
    ctx: &super::context::CrateContext,
    callbacks: QueryCallbacks,
) -> Result<PassOutcome, String> {
    let _compiler = crate::try_lock_compiler(crate::lock_timeout())?;
    let texts = callbacks.texts.clone();
    let panicked = callbacks.panicked.clone();
    let fatal = callbacks.fatal.clone();
    let mut args: Vec<String> = Vec::with_capacity(ctx.rustc_args.len() + 1);
    args.push("du-t3-driver".to_string());
    args.extend(ctx.rustc_args.iter().cloned());

    let worker_panicked = panicked.clone();
    let worker_fatal = fatal.clone();
    let worker = std::thread::Builder::new()
        .name("du-t3-mcp-query".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let mut callbacks = callbacks;
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                rustc_driver::catch_fatal_errors(|| {
                    rustc_driver::run_compiler(&args, &mut callbacks);
                })
                .is_ok()
            }));
            match result {
                Ok(ok) => ok,
                Err(payload) => {
                    if payload.is::<rustc_errors::FatalErrorMarker>() {
                        worker_fatal.store(true, Ordering::SeqCst);
                    } else {
                        let msg = panic_message(payload.as_ref());
                        let mut slot = worker_panicked
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        if slot.is_none() {
                            *slot = Some(msg);
                        }
                    }
                    false
                }
            }
        });

    let success = match worker {
        Ok(handle) => handle.join().unwrap_or(false),
        Err(_) => false,
    };
    let captured = {
        let mut texts = texts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *texts)
    };
    let panic = panicked
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    Ok(PassOutcome {
        success,
        captured,
        panic,
        fatal: fatal.load(Ordering::SeqCst),
    })
}

/// Format a clean single-line error from captured diagnostic text.
pub(crate) fn clean_error(captured: &[String], fallback: &str) -> String {
    let joined = captured
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    if joined.is_empty() {
        fallback.to_string()
    } else {
        joined
    }
}

/// Synthesize structured diagnostics for captured compiler error text.
pub(crate) fn failure_diagnostics(
    mut diagnostics: Vec<DttDiagnostic>,
    captured: &[String],
) -> Vec<DttDiagnostic> {
    for text in captured {
        let message = text.trim().to_string();
        if message.is_empty() || message.starts_with("error: aborting due to") {
            continue;
        }
        if diagnostics.iter().any(|d| d.message == message) {
            continue;
        }
        diagnostics.push(DttDiagnostic::error(DiagKind::InferTypeMismatch, message));
    }
    diagnostics
}

/// Create empty query callbacks for one mode.
pub(crate) fn make_callbacks(
    ctx: &super::context::CrateContext,
    mode: QueryMode,
    overlays: BTreeMap<PathBuf, String>,
    sink: DiagSink,
) -> (QueryCallbacks, Arc<Mutex<Vec<String>>>, Arc<Mutex<Option<QueryOutput>>>) {
    let texts = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::new(Mutex::new(None));
    let callbacks = QueryCallbacks {
        mode,
        overlays,
        project_dir: ctx.project_dir.clone(),
        sink,
        texts: texts.clone(),
        output: output.clone(),
        panicked: Arc::new(Mutex::new(None)),
        fatal: Arc::new(AtomicBool::new(false)),
        buffer: Arc::new(Mutex::new(BufferState::default())),
    };
    (callbacks, texts, output)
}

/// Helper for `probe.rs` to build `<term as InferType>::Type` projections.
pub(crate) fn probe_module(tcx: TyCtxt<'_>) -> Option<DefId> {
    compat::find_child_mod(tcx, LOCAL_CRATE.as_def_id(), "__du_t3_query_probe")
}
