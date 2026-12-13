//! In-process `rustc_driver` queries.
//!
//! Every query runs on a fresh 16 MB worker thread with a silent,
//! text-capturing emitter and an in-memory [`FileLoader`] overlay. Nothing is
//! ever written into the user's source tree: probe modules are injected by
//! substituting the crate root's contents in memory, so the Phase 3.4 language
//! server can reuse the same path for unsaved buffers.

use std::collections::BTreeMap;
use std::io;
use std::panic::AssertUnwindSafe;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use rustc_driver::Compilation;
use rustc_errors::DiagInner;
use rustc_errors::emitter::Emitter;
use rustc_hir::def_id::{DefId, LOCAL_CRATE};
use rustc_interface::interface;
use rustc_middle::ty::{self, ParamEnv, Ty, TyCtxt, TypeVisitableExt};
use rustc_span::source_map::{FileLoader, RealFileLoader, SourceMap};

use crate::checks;
use crate::compat;
use crate::diag::{DiagSink, DttDiagnostic, Severity, SpanInfo};
use crate::emitter::DttEmitter;
use crate::pretty;
use crate::program::Program;

use super::context::CrateContext;
use super::extract::{
    build_definition_hovers, build_domains, build_goals, build_inlay_hints, build_summary,
};
use super::types::{
    AmbientBinding, CheckEqResult, EvalResult, HoleInfoView, HoverInfo, InlayHintInfo,
    ProgramSummary,
};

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
    pub(crate) info: HoverInfo,
}

impl HoverEntry {
    /// Build an entry from a span and its rendered payload, recording the span
    /// on the payload when the caller did not already supply one.
    pub(crate) fn new(span: SpanInfo, mut info: HoverInfo) -> Self {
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
    pub(crate) ambient_bindings: Vec<AmbientBinding>,
    /// Nearest scrutinee domain.
    pub(crate) scrutinee_domain: Option<String>,
    /// Constructors still missing from the nearest match.
    pub(crate) missing_arms: Vec<String>,
    /// Named typed holes in the enclosing function.
    pub(crate) holes: BTreeMap<String, HoleInfoView>,
}

/// The full result of one analysis pass, cached by the service.
#[derive(Clone, Debug)]
pub(crate) struct AnalysisOutput {
    /// Discovered program summary.
    pub(crate) summary: ProgramSummary,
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
    /// Function goal entries.
    pub(crate) goals: Vec<GoalEntry>,
    /// Recorded hover targets for definitions, `let` bindings, and returns.
    pub(crate) hovers: Vec<HoverEntry>,
    /// Inlay hints for reduced bindings and matching functions.
    pub(crate) inlay_hints: Vec<InlayHintInfo>,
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

/// A silent emitter that records rendered message text for clean error returns.
struct TextCaptureEmitter {
    inner: DttEmitter,
    texts: Arc<Mutex<Vec<String>>>,
}

impl TextCaptureEmitter {
    /// Wrap a silent `DttEmitter` and share `texts`.
    fn new(inner: DttEmitter, texts: Arc<Mutex<Vec<String>>>) -> Self {
        Self { inner, texts }
    }
}

impl Emitter for TextCaptureEmitter {
    fn emit_diagnostic(&mut self, diag: DiagInner) {
        let text = compat::diag_plain_text(&diag);
        if !text.trim().is_empty() {
            let mut texts = self
                .texts
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            texts.push(text);
        }
        self.inner.emit_diagnostic(diag);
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
enum QueryMode {
    /// Collect the program summary, diagnostics, domain arms, and goals.
    Analyze,
    /// Evaluate one expression.
    Eval {
        expr: String,
        imports: Vec<String>,
    },
    /// Decide definitional equality of two expressions.
    CheckEq {
        lhs: String,
        rhs: String,
        imports: Vec<String>,
    },
}

/// What one compiler pass computed.
#[derive(Clone, Debug)]
enum QueryOutput {
    /// An analysis pass result.
    Analyze(AnalysisOutput),
    /// An evaluation result.
    Eval(EvalResult),
    /// An equality result.
    CheckEq(CheckEqResult),
}

/// Callbacks driving one in-process query.
struct QueryCallbacks {
    mode: QueryMode,
    overlays: BTreeMap<PathBuf, String>,
    project_dir: PathBuf,
    sink: DiagSink,
    texts: Arc<Mutex<Vec<String>>>,
    output: Arc<Mutex<Option<QueryOutput>>>,
}

impl rustc_driver::Callbacks for QueryCallbacks {
    fn config(&mut self, config: &mut interface::Config) {
        config.file_loader = Some(Box::new(OverlayFileLoader::new(
            self.overlays.clone(),
            self.project_dir.clone(),
        )));
        let sink = self.sink.clone();
        let texts = self.texts.clone();
        config.psess_created = Some(Box::new(move |psess| {
            let sm = psess.clone_source_map();
            let inner = compat::make_silent_snippet_emitter(sm);
            let dtt = DttEmitter::new(inner, sink.clone());
            psess
                .dcx()
                .set_emitter(Box::new(TextCaptureEmitter::new(dtt, texts.clone())));
        }));
    }

    fn after_expansion<'tcx>(
        &mut self,
        _compiler: &interface::Compiler,
        tcx: TyCtxt<'tcx>,
    ) -> Compilation {
        let mode = self.mode.clone();
        let sink = self.sink.clone();
        let computed = std::panic::catch_unwind(AssertUnwindSafe(|| {
            compute(&mode, tcx, &sink)
        }));
        match computed {
            Ok(Some(output)) => {
                let mut slot = self
                    .output
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                *slot = Some(output);
            }
            Ok(None) => {}
            Err(_) => {
                let mut texts = self
                    .texts
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                texts.push("du-t3 query panicked inside the compiler pass".to_string());
            }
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
        QueryMode::Eval { expr, imports } => Some(QueryOutput::Eval(eval_impl(tcx, expr, imports))),
        QueryMode::CheckEq { lhs, rhs, imports } => Some(QueryOutput::CheckEq(check_eq_impl(
            tcx, lhs, rhs, imports,
        ))),
    }
}

/// Run one compiler pass on a fresh 16 MB worker thread.
///
/// The whole pass — work augmentation, normalization, and trait-solver
/// queries alike — holds the process-wide [`crate::lock_compiler`] guard, so
/// concurrent service calls serialize on rustc's global state instead of
/// racing inside `run_compiler`.
fn run_pass(ctx: &CrateContext, callbacks: QueryCallbacks) -> (bool, Vec<String>) {
    let _compiler = crate::lock_compiler();
    let texts = callbacks.texts.clone();
    let mut args: Vec<String> = Vec::with_capacity(ctx.rustc_args.len() + 1);
    args.push("du-t3-driver".to_string());
    args.extend(ctx.rustc_args.iter().cloned());

    let worker = std::thread::Builder::new()
        .name("du-t3-mcp-query".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let mut callbacks = callbacks;
            std::panic::catch_unwind(AssertUnwindSafe(|| {
                rustc_driver::catch_fatal_errors(|| {
                    rustc_driver::run_compiler(&args, &mut callbacks);
                })
                .is_ok()
            }))
            .unwrap_or(false)
        });

    let success = match worker {
        Ok(handle) => handle.join().unwrap_or(false),
        Err(_) => false,
    };
    let mut texts = texts
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    (success, std::mem::take(&mut *texts))
}

/// Analyze `ctx`, returning the collected program, diagnostics, and goals.
pub(crate) fn analyze_crate(
    ctx: &CrateContext,
    overlays: &BTreeMap<PathBuf, String>,
) -> Result<AnalysisOutput, String> {
    let sink = DiagSink::new();
    let texts = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::new(Mutex::new(None));
    let callbacks = QueryCallbacks {
        mode: QueryMode::Analyze,
        overlays: overlays.clone(),
        project_dir: ctx.project_dir.clone(),
        sink,
        texts: texts.clone(),
        output: output.clone(),
    };
    let (success, captured) = run_pass(ctx, callbacks);
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(QueryOutput::Analyze(mut result)) = slot.take() else {
        return Err(clean_error(&captured, "the DTT analysis pass did not run"));
    };
    let has_error = result
        .diagnostics
        .iter()
        .any(|diag| diag.severity == Severity::Error);
    result.has_rustc_errors = result.has_rustc_errors || (!success && !has_error);
    result.captured_errors = captured;
    result.ok = result.ok && success && !has_error && !result.has_rustc_errors;
    Ok(result)
}

/// Whether `expr` uses `du_t3::program!` surface-block syntax (`{ let ...; ... }`,
/// `match ...`, leading `use ...;`, or an inline `zstruct` literal containing `{`)
/// and should therefore be lowered through a synthetic `zfn` inside `du_t3::program!`.
fn is_surface_block(expr: &str) -> bool {
    let t = expr.trim();
    t.starts_with('{')
        || t.starts_with("match ")
        || t.starts_with("match\n")
        || t.starts_with("match\t")
        || t.starts_with("use ")
        || t.starts_with("use\n")
        || t.starts_with("use\t")
        || t.contains('{')
}

/// Evaluate `expr` in the target crate's context.
///
/// Accepts both plain Rust type-level DTT expressions (e.g.
/// `TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>`) and full `du_t3::program!`
/// surface blocks (`{ let X: ... = ...; ... }`, `match ...`, inline `zstruct`
/// literals, `use ...; ...`).
pub(crate) fn eval(
    ctx: &CrateContext,
    overlays: &BTreeMap<PathBuf, String>,
    expr: &str,
    imports: &[String],
) -> Result<EvalResult, String> {
    let mut overlays = overlays.clone();
    let probe = if is_surface_block(expr) {
        format!(
            "\n\n#[doc(hidden)]\n\
             #[allow(unused_imports, dead_code, non_snake_case, non_camel_case_types)]\n\
             mod __du_t3_query_probe {{\n\
                 use super::*;\n{}\
                 du_t3::setup!();\n\
                 du_t3::program! {{\n\
                     zfn __Eval<__U: Unit::AsTrait>: Eval {{\n\
                         {}\n\
                     }}\n\
                 }}\n\
                 pub type __Probe = __Eval::Call<Unit::Tt>;\n\
             }}\n",
            import_lines(imports),
            expr
        )
    } else {
        format!(
            "\n\n#[doc(hidden)]\n\
             #[allow(unused_imports, dead_code, non_snake_case, non_camel_case_types)]\n\
             mod __du_t3_query_probe {{\n\
                 use super::*;\n{}\
                 pub type __Probe = {};\n\
             }}\n",
            import_lines(imports),
            expr
        )
    };
    install_probe(ctx, &mut overlays, &probe);
    let sink = DiagSink::new();
    let texts = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::new(Mutex::new(None));
    let callbacks = QueryCallbacks {
        mode: QueryMode::Eval {
            expr: expr.to_string(),
            imports: imports.to_vec(),
        },
        overlays,
        project_dir: ctx.project_dir.clone(),
        sink,
        texts: texts.clone(),
        output: output.clone(),
    };
    let (_success, captured) = run_pass(ctx, callbacks);
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::Eval(mut result)) => {
            if !result.ok {
                result.error = Some(clean_error(
                    &captured,
                    result
                        .error
                        .as_deref()
                        .unwrap_or("could not evaluate the expression"),
                ));
            }
            Ok(result)
        }
        _ => Ok(EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some(clean_error(
                &captured,
                "could not parse or resolve the expression",
            )),
        }),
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
             use super::*;\n{}\
             pub type __Lhs = {};\n\
             pub type __Rhs = {};\n\
         }}\n",
        import_lines(imports),
        lhs,
        rhs
    );
    install_probe(ctx, &mut overlays, &probe);
    let sink = DiagSink::new();
    let texts = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::new(Mutex::new(None));
    let callbacks = QueryCallbacks {
        mode: QueryMode::CheckEq {
            lhs: lhs.to_string(),
            rhs: rhs.to_string(),
            imports: imports.to_vec(),
        },
        overlays,
        project_dir: ctx.project_dir.clone(),
        sink,
        texts: texts.clone(),
        output: output.clone(),
    };
    let (_success, captured) = run_pass(ctx, callbacks);
    let mut slot = output
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match slot.take() {
        Some(QueryOutput::CheckEq(mut result)) => {
            if !result.ok {
                result.error = Some(clean_error(
                    &captured,
                    result.error.as_deref().unwrap_or("could not check equality"),
                ));
            }
            Ok(result)
        }
        _ => Ok(CheckEqResult {
            ok: false,
            equal: false,
            lhs: lhs.to_string(),
            rhs: rhs.to_string(),
            lhs_normalized: None,
            rhs_normalized: None,
            error: Some(clean_error(
                &captured,
                "could not parse or resolve the equality operands",
            )),
        }),
    }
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

/// Format a clean single-line error from captured diagnostic text.
fn clean_error(captured: &[String], fallback: &str) -> String {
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

/// Find the injected probe module in the local crate.
fn probe_module(tcx: TyCtxt<'_>) -> Option<DefId> {
    compat::find_child_mod(tcx, LOCAL_CRATE.as_def_id(), "__du_t3_query_probe")
}

/// Build `<term as InferType>::Type` and normalize it in `param_env`, normalizing
/// `<Type as Eval>::__DttEvalOut` when `InferType::Type` remains a projection.
pub(crate) fn inferred_type_in<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    param_env: ParamEnv<'tcx>,
    term: Ty<'tcx>,
) -> Option<String> {
    let projection = compat::new_projection(tcx, prog.kernel.infer_type_assoc, term);
    let normalized = compat::normalize_ty(tcx, param_env, projection);
    if normalized.references_error() {
        return None;
    }
    if normalized != projection && compat::as_projection(normalized).is_none() {
        return Some(pretty::pretty_ty(tcx, prog, normalized));
    }
    let eval_proj = compat::new_projection(tcx, prog.kernel.eval_out_assoc, normalized);
    let eval_norm = compat::normalize_ty(tcx, param_env, eval_proj);
    if !eval_norm.references_error()
        && eval_norm != eval_proj
        && compat::as_projection(eval_norm).is_none()
    {
        return Some(pretty::pretty_ty(tcx, prog, eval_norm));
    }
    Some(pretty::pretty_ty(tcx, prog, normalized))
}

/// Build `<term as InferType>::Type` and normalize it in the empty env.
fn inferred_type<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    term: Ty<'tcx>,
) -> Option<String> {
    inferred_type_in(tcx, prog, ParamEnv::empty(), term)
}

/// Compute one `Analyze` pass.
fn analyze<'tcx>(tcx: TyCtxt<'tcx>, sink: &DiagSink) -> AnalysisOutput {
    let crate_name = tcx.crate_name(LOCAL_CRATE).to_string();
    let Some(prog) = Program::collect(tcx) else {
        return AnalysisOutput {
            summary: ProgramSummary {
                crate_name,
                ..ProgramSummary::default()
            },
            diagnostics: sink.snapshot(),
            ok: tcx.dcx().has_errors().is_none(),
            has_rustc_errors: tcx.dcx().has_errors().is_some(),
            captured_errors: Vec::new(),
            domains: Vec::new(),
            goals: Vec::new(),
            hovers: Vec::new(),
            inlay_hints: Vec::new(),
            crate_name: tcx.crate_name(LOCAL_CRATE).to_string(),
        };
    };
    crate::emitter::with_incidental_suppressed(|| checks::run_all(tcx, &prog, sink));
    let hole_infos: BTreeMap<_, HoleInfoView> = prog
        .local_holes
        .iter()
        .filter_map(|&hid| prog.holes.get(&hid).map(|h| (hid, h.to_view(tcx, &prog))))
        .collect();
    let summary = build_summary(tcx, &prog, &hole_infos, &crate_name);
    let domains = build_domains(tcx, &prog);
    let goals = build_goals(tcx, &prog, &hole_infos);
    let mut hovers = build_definition_hovers(tcx, &prog, &hole_infos);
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
        goals,
        hovers,
        inlay_hints,
        crate_name,
    }
}

/// Compute one `Eval` pass.
fn eval_impl(tcx: TyCtxt<'_>, expr: &str, _imports: &[String]) -> EvalResult {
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
    let normalized = compat::normalize_ty(tcx, ParamEnv::empty(), ty);
    if normalized.references_error() {
        return EvalResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("evaluation produced an unresolved DTT type".to_string()),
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
    EvalResult {
        ok: true,
        input: expr.to_string(),
        normalized: Some(pretty::pretty_ty(tcx, &prog, normalized)),
        inferred_type: inferred_type(tcx, &prog, normalized),
        error: None,
    }
}

/// Compute one `CheckEq` pass.
fn check_eq_impl(tcx: TyCtxt<'_>, lhs: &str, rhs: &str, _imports: &[String]) -> CheckEqResult {
    let mut result = CheckEqResult {
        ok: false,
        equal: false,
        lhs: lhs.to_string(),
        rhs: rhs.to_string(),
        lhs_normalized: None,
        rhs_normalized: None,
        error: None,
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
    let lhs_norm = compat::normalize_ty(tcx, ParamEnv::empty(), lhs_ty);
    let rhs_norm = compat::normalize_ty(tcx, ParamEnv::empty(), rhs_ty);
    if lhs_norm.references_error() || rhs_norm.references_error() {
        result.error = Some("normalization produced an unresolved DTT type".to_string());
        return result;
    }
    let Some(prog) = Program::collect(tcx) else {
        result.error = Some("the du-t3 kernel crate `du_t3_core` is not linked".to_string());
        return result;
    };
    result.lhs_normalized = Some(pretty::pretty_ty(tcx, &prog, lhs_norm));
    result.rhs_normalized = Some(pretty::pretty_ty(tcx, &prog, rhs_norm));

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
    result.ok = true;
    result
}

/// Whether two file strings refer to the same source file.
///
/// Absolute paths are compared by canonicalization, falling back to a
/// component-normalized comparison. A relative path is resolved against the
/// current directory first, and the component-wise `ends_with` fallback only
/// applies while one side is relative. Two absolute paths are never matched on
/// their bare `file_name()` alone, so `a/lib.rs` and `b/lib.rs` stay distinct.
pub(crate) fn same_file(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let a_path = Path::new(a);
    let b_path = Path::new(b);
    match (a_path.is_absolute(), b_path.is_absolute()) {
        (true, true) => same_absolute(a_path, b_path),
        (false, false) => normalize_components(a_path) == normalize_components(b_path),
        (true, false) => same_absolute_relative(a_path, b_path),
        (false, true) => same_absolute_relative(b_path, a_path),
    }
}

/// Compare two absolute paths by canonical form, then by normalized form.
fn same_absolute(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => normalize_components(a) == normalize_components(b),
    }
}

/// Compare an absolute path with a relative one.
fn same_absolute_relative(absolute: &Path, relative: &Path) -> bool {
    if let Ok(dir) = std::env::current_dir() {
        if same_absolute(absolute, &dir.join(relative)) {
            return true;
        }
    }
    let normalized_relative = normalize_components(relative);
    normalized_relative.components().count() > 1
        && normalize_components(absolute).ends_with(&normalized_relative)
}

/// Normalize `.` and `..` components without touching the filesystem.
fn normalize_components(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Whether `(line, col)` lies inside a 1-based span.
///
/// A zero column means the caller only knows the line, so line containment is
/// used instead.
pub(crate) fn span_contains(
    start_line: usize,
    start_col: usize,
    end_line: usize,
    end_col: usize,
    line: usize,
    col: usize,
) -> bool {
    if col == 0 {
        return start_line <= line && line <= end_line;
    }
    (line, col) >= (start_line, start_col) && (line, col) <= (end_line, end_col)
}

/// Find the innermost `zfn` / `_match_k` goal whose span contains the cursor.
///
/// Returns `None` when the cursor is outside every function, matching the
/// `InspectGoalResult::enclosing_fn` docstring.
pub(crate) fn goal_at<'a>(
    goals: &'a [GoalEntry],
    file: &str,
    line: usize,
    col: usize,
) -> Option<&'a GoalEntry> {
    let mut containing: Option<&GoalEntry> = None;
    for goal in goals {
        if !same_file(&goal.file, file) {
            continue;
        }
        if !span_contains(
            goal.start_line,
            goal.start_col,
            goal.end_line,
            goal.end_col,
            line,
            col,
        ) {
            continue;
        }
        if containing.is_none_or(|current| {
            (goal.start_line, goal.start_col) >= (current.start_line, current.start_col)
        }) {
            containing = Some(goal);
        }
    }
    containing
}

/// Filter diagnostics whose span contains the cursor in `file`.
pub(crate) fn diagnostics_at(
    diagnostics: &[DttDiagnostic],
    file: &str,
    line: usize,
    col: usize,
) -> Vec<DttDiagnostic> {
    diagnostics
        .iter()
        .filter(|diag| {
            diag.span.as_ref().is_some_and(|span| {
                same_file(&span.file, file)
                    && span_contains(
                        span.line,
                        span.col,
                        span.end_line.max(span.line),
                        span.end_col.max(span.col),
                        line,
                        col,
                    )
            })
        })
        .cloned()
        .collect()
}
