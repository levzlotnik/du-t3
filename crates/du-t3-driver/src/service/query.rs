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
use rustc_errors::emitter::Emitter;
use rustc_errors::DiagInner;
use rustc_hir::def_id::{DefId, LOCAL_CRATE};
use rustc_interface::interface;
use rustc_middle::ty::{self, ParamEnv, Ty, TyCtxt, TyKind, TypeVisitableExt};
use rustc_span::source_map::{FileLoader, RealFileLoader, SourceMap};
use rustc_span::{Span, Symbol};

use crate::checks;
use crate::compat;
use crate::diag::{self, DiagSink, DttDiagnostic, Severity, SpanInfo};
use crate::emitter::DttEmitter;
use crate::pretty;
use crate::program::{Domain, Program, ZfnDef, ZfnKind};

use super::context::CrateContext;
use super::types::{
    AmbientBinding, CheckEqResult, CtorSummary, DeclZfnSummary, HoverInfo, InlayHintInfo,
    NormalizeResult, ProgramSummary, StructItemSummary, ZenumSummary, ZfnSummary, ZstructSummary,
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
    fn new(span: SpanInfo, mut info: HoverInfo) -> Self {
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
    /// Normalize one expression.
    Normalize {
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
    /// A normalization result.
    Normalize(NormalizeResult),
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
        QueryMode::Normalize { expr, imports } => {
            Some(QueryOutput::Normalize(normalize_impl(tcx, expr, imports)))
        }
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
    result.ok = success && !has_error;
    Ok(result)
}

/// Normalize `expr` in the target crate's context.
pub(crate) fn normalize(
    ctx: &CrateContext,
    overlays: &BTreeMap<PathBuf, String>,
    expr: &str,
    imports: &[String],
) -> Result<NormalizeResult, String> {
    let mut overlays = overlays.clone();
    let probe = format!(
        "\n\n#[doc(hidden)]\n\
         #[allow(unused_imports, dead_code, non_snake_case, non_camel_case_types)]\n\
         mod __du_t3_query_probe {{\n\
             use super::*;\n{}\
             pub type __Probe = {};\n\
         }}\n",
        import_lines(imports),
        expr
    );
    install_probe(ctx, &mut overlays, &probe);
    let sink = DiagSink::new();
    let texts = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::new(Mutex::new(None));
    let callbacks = QueryCallbacks {
        mode: QueryMode::Normalize {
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
        Some(QueryOutput::Normalize(mut result)) => {
            if !result.ok {
                result.error = Some(clean_error(
                    &captured,
                    result
                        .error
                        .as_deref()
                        .unwrap_or("could not normalize the expression"),
                ));
            }
            Ok(result)
        }
        _ => Ok(NormalizeResult {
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

/// Build `<term as InferType>::Type` and normalize it in `param_env`.
fn inferred_type_in<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ParamEnv<'tcx>,
    term: Ty<'tcx>,
) -> Option<String> {
    let kernel = compat::find_crate(tcx, "du_t3_core")
        .or_else(|| compat::find_crate(tcx, "du_t3"))?;
    let infer_trait = compat::find_child(tcx, kernel.as_def_id(), "InferType")?.0;
    let type_assoc = compat::find_child(tcx, infer_trait, "Type")?.0;
    let projection = compat::new_projection(tcx, type_assoc, term);
    let normalized = compat::normalize_ty(tcx, param_env, projection);
    if normalized.references_error() {
        return None;
    }
    Some(pretty::pretty_ty(tcx, normalized))
}

/// Build `<term as InferType>::Type` and normalize it in the empty env.
fn inferred_type<'tcx>(tcx: TyCtxt<'tcx>, term: Ty<'tcx>) -> Option<String> {
    inferred_type_in(tcx, ParamEnv::empty(), term)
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
            domains: Vec::new(),
            goals: Vec::new(),
            hovers: Vec::new(),
            inlay_hints: Vec::new(),
            crate_name: tcx.crate_name(LOCAL_CRATE).to_string(),
        };
    };
    crate::emitter::with_incidental_suppressed(|| checks::run_all(tcx, &prog, sink));
    let summary = build_summary(tcx, &prog, &crate_name);
    let domains = build_domains(tcx, &prog);
    let goals = build_goals(tcx, &prog);
    let mut hovers = build_definition_hovers(tcx, &prog);
    let inlay_hints = build_inlay_hints(tcx, &prog, &mut hovers);
    let diagnostics = sink.snapshot();
    let ok = tcx.dcx().has_errors().is_none()
        && !diagnostics
            .iter()
            .any(|diag| diag.severity == Severity::Error);
    AnalysisOutput {
        summary,
        diagnostics,
        ok,
        domains,
        goals,
        hovers,
        inlay_hints,
        crate_name,
    }
}

/// Compute one `Normalize` pass.
fn normalize_impl(tcx: TyCtxt<'_>, expr: &str, _imports: &[String]) -> NormalizeResult {
    let Some(module) = probe_module(tcx) else {
        return NormalizeResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("could not locate the injected query probe module".to_string()),
        };
    };
    let Some((alias, _)) = compat::find_child(tcx, module, "__Probe") else {
        return NormalizeResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("could not locate the injected `__Probe` alias".to_string()),
        };
    };
    let ty = compat::type_of(tcx, alias);
    if tcx.dcx().has_errors().is_some() || ty.references_error() {
        return NormalizeResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("the expression did not resolve to a well-formed DTT type".to_string()),
        };
    }
    let normalized = compat::normalize_ty(tcx, ParamEnv::empty(), ty);
    if normalized.references_error() {
        return NormalizeResult {
            ok: false,
            input: expr.to_string(),
            normalized: None,
            inferred_type: None,
            error: Some("normalization produced an unresolved DTT type".to_string()),
        };
    }
    NormalizeResult {
        ok: true,
        input: expr.to_string(),
        normalized: Some(pretty::pretty_ty(tcx, normalized)),
        inferred_type: inferred_type(tcx, ty),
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
    result.lhs_normalized = Some(pretty::pretty_ty(tcx, lhs_norm));
    result.rhs_normalized = Some(pretty::pretty_ty(tcx, rhs_norm));

    let Some(kernel) = compat::find_crate(tcx, "du_t3_core")
        .or_else(|| compat::find_crate(tcx, "du_t3"))
    else {
        result.error = Some("the du-t3 kernel crate is not linked".to_string());
        return result;
    };
    let Some((assert_eq, _)) = compat::find_child(tcx, kernel.as_def_id(), "AssertEq") else {
        result.error = Some("the `AssertEq` kernel trait is missing".to_string());
        return result;
    };
    let args = tcx.mk_args_from_iter(
        [
            ty::GenericArg::from(lhs_ty),
            ty::GenericArg::from(rhs_ty),
        ]
        .into_iter(),
    );
    let trait_ref = ty::TraitRef::new_from_args(tcx, assert_eq, args);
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
            result.error = Some("trait solver overflowed while checking AssertEq".to_string());
            return result;
        }
    }
    result.ok = true;
    result
}

/// Render the non-lifetime parameters of `def_id` (excluding `Self`).
fn param_names(tcx: TyCtxt<'_>, def_id: DefId) -> Vec<String> {
    tcx.generics_of(def_id)
        .own_params
        .iter()
        .filter(|param| !matches!(param.kind, ty::GenericParamDefKind::Lifetime))
        .filter(|param| param.name.as_str() != "Self")
        .map(|param| param.name.to_string())
        .collect()
}

/// Render the first declared bound on an associated type, if any.
fn assoc_bound(tcx: TyCtxt<'_>, assoc: DefId) -> Option<String> {
    let bounds = tcx.item_bounds(assoc).instantiate_identity().skip_normalization();
    for clause in bounds.iter() {
        let ty::ClauseKind::Trait(predicate) = clause.kind().skip_binder() else {
            continue;
        };
        let rendered = pretty::pretty_trait_ref(tcx, predicate.trait_ref);
        if rendered.ends_with("::Sized") || rendered == "Sized" {
            continue;
        }
        return Some(rendered);
    }
    None
}

/// Render a span through the source map.
fn span_of(tcx: TyCtxt<'_>, span: Span) -> Option<SpanInfo> {
    diag::span_info(tcx.sess.source_map(), span)
}

/// Build the full `ProgramSummary`.
fn build_summary<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    crate_name: &str,
) -> ProgramSummary {
    let mut zenums: Vec<ZenumSummary> = Vec::new();
    let mut zstructs: Vec<ZstructSummary> = Vec::new();
    let mut decl_zfns: Vec<DeclZfnSummary> = Vec::new();
    for domain in prog.domains.values() {
        match domain {
            Domain::Zenum(z) => {
                let name = compat::clean_def_path(tcx, z.mod_id);
                let ctors = z
                    .ctors
                    .iter()
                    .map(|ctor| CtorSummary {
                        name: ctor.name.to_string(),
                        arm_skeleton: checks::ctor_skeleton(tcx, ctor),
                    })
                    .collect();
                zenums.push(ZenumSummary {
                    name,
                    params: param_names(tcx, z.as_trait),
                    indices: z.indices.iter().map(|s| s.to_string()).collect(),
                    ctors,
                    span: span_of(tcx, z.span),
                });
            }
            Domain::Zstruct(s) => {
                let name = compat::clean_def_path(tcx, s.mod_id);
                let items = s
                    .items
                    .iter()
                    .map(|item| StructItemSummary {
                        kind: assoc_kind_name(item.kind),
                        name: item.name.to_string(),
                        has_default: item.has_default,
                    })
                    .collect();
                let has_dyn_trait = compat::find_child(tcx, s.mod_id, "AsDynTrait").is_some();
                zstructs.push(ZstructSummary {
                    name,
                    params: param_names(tcx, s.as_trait),
                    items,
                    has_dyn_trait,
                    span: span_of(tcx, s.span),
                });
            }
            Domain::DeclZfn(d) => {
                let name = compat::clean_def_path(tcx, d.mod_id);
                decl_zfns.push(DeclZfnSummary {
                    name,
                    params: param_names(tcx, d.as_trait),
                    return_bound: d.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc)),
                    span: span_of(tcx, d.span),
                });
            }
        }
    }
    zenums.sort_by(|a, b| a.name.cmp(&b.name));
    zstructs.sort_by(|a, b| a.name.cmp(&b.name));
    decl_zfns.sort_by(|a, b| a.name.cmp(&b.name));

    let mut zfns: Vec<ZfnSummary> = Vec::new();
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let (kind, sig_name) = match &zfn.kind {
            ZfnKind::Standalone => ("zfn".to_string(), None),
            ZfnKind::ImplOf { sig_mod } => (
                "zfn_as".to_string(),
                sig_mod.map(|id| compat::clean_def_path(tcx, id)),
            ),
            ZfnKind::NestedMatch { .. } => continue,
        };
        zfns.push(ZfnSummary {
            name: compat::clean_def_path(tcx, zfn.mod_id),
            kind,
            sig_name,
            params: zfn
                .call_alias
                .map(|alias| param_names(tcx, alias))
                .unwrap_or_default(),
            return_bound: zfn.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc)),
            is_matching: zfn.scrut_slot.is_some(),
            scrut_domain: zfn.scrut_dom.map(|id| compat::clean_def_path(tcx, id)),
            span: span_of(tcx, zfn.span),
        });
    }
    zfns.sort_by(|a, b| a.name.cmp(&b.name));

    ProgramSummary {
        crate_name: crate_name.to_string(),
        zenums,
        zstructs,
        decl_zfns,
        zfns,
    }
}

/// Render an associated item kind.
fn assoc_kind_name(kind: ty::AssocKind) -> String {
    match kind {
        ty::AssocKind::Type { .. } => "type".to_string(),
        ty::AssocKind::Const { .. } => "const".to_string(),
        ty::AssocKind::Fn { .. } => "fn".to_string(),
    }
}

/// The final segment of a fully qualified path.
fn short_name(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// Render an `AsTrait<...>` type from its non-`Self` parameters and indices.
fn as_trait_type(name: &str, params: &[String], indices: &[String]) -> String {
    let mut args = params.to_vec();
    args.extend(indices.iter().map(|index| format!("{index} = ...")));
    if args.is_empty() {
        format!("{name}::AsTrait")
    } else {
        format!("{name}::AsTrait<{}>", args.join(", "))
    }
}

/// Build hover entries for local `zenum`, `zstruct`, `decl zfn`, and `zfn`
/// definitions.
fn build_definition_hovers<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<HoverEntry> {
    let mut out = Vec::new();
    for domain in prog.domains.values() {
        match domain {
            Domain::Zenum(z) if z.is_local => {
                let Some(span) = span_of(tcx, z.span) else {
                    continue;
                };
                let name = compat::clean_def_path(tcx, z.mod_id);
                let params = param_names(tcx, z.as_trait);
                let indices: Vec<String> = z.indices.iter().map(|s| s.to_string()).collect();
                let ctors = z
                    .ctors
                    .iter()
                    .map(|ctor| format!("- `{}`", checks::ctor_skeleton(tcx, ctor)))
                    .collect::<Vec<_>>()
                    .join("\n");
                out.push(HoverEntry::new(
                    span,
                    HoverInfo {
                        title: format!("zenum {}", short_name(&name)),
                        dtt_type: Some(as_trait_type(&name, &params, &indices)),
                        normalized: None,
                        detail: Some(format!("Constructors:\n{ctors}")),
                        span: None,
                    },
                ));
            }
            Domain::Zstruct(s) if s.is_local => {
                let Some(span) = span_of(tcx, s.span) else {
                    continue;
                };
                let name = compat::clean_def_path(tcx, s.mod_id);
                let items = s
                    .items
                    .iter()
                    .map(|item| {
                        format!("- `{} {}`", assoc_kind_name(item.kind), item.name)
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                out.push(HoverEntry::new(
                    span,
                    HoverInfo {
                        title: format!("zstruct {}", short_name(&name)),
                        dtt_type: Some(as_trait_type(&name, &[], &[])),
                        normalized: None,
                        detail: Some(format!("Record items:\n{items}")),
                        span: None,
                    },
                ));
            }
            Domain::DeclZfn(d) if d.is_local => {
                let Some(span) = span_of(tcx, d.span) else {
                    continue;
                };
                let name = compat::clean_def_path(tcx, d.mod_id);
                let params = param_names(tcx, d.as_trait);
                let detail = d.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc));
                out.push(HoverEntry::new(
                    span,
                    HoverInfo {
                        title: format!("decl zfn {}", short_name(&name)),
                        dtt_type: Some(as_trait_type(&name, &params, &[])),
                        normalized: None,
                        detail: detail.map(|bound| format!("Return bound: `{bound}`")),
                        span: None,
                    },
                ));
            }
            _ => {}
        }
    }

    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        if matches!(zfn.kind, ZfnKind::NestedMatch { .. }) {
            continue;
        }
        let Some(span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let name = compat::clean_def_path(tcx, zfn.mod_id);
        let params = zfn
            .call_alias
            .map(|alias| param_names(tcx, alias))
            .unwrap_or_default();
        let return_bound = zfn.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc));
        let kind = match zfn.kind {
            ZfnKind::ImplOf { .. } => "zfn as",
            _ => "zfn",
        };
        let call = if params.is_empty() {
            format!("{name}::Call")
        } else {
            format!("{name}::Call<{}>", params.join(", "))
        };
        let dtt_type = match &return_bound {
            Some(bound) => format!("{call} -> {bound}"),
            None => call,
        };
        let mut detail = String::new();
        if !params.is_empty() {
            detail.push_str(&format!("Parameters: {}\n", params.join(", ")));
        }
        if let Some(scrut) = zfn.scrut_dom {
            detail.push_str(&format!(
                "Scrutinee domain: `{}`\n",
                compat::clean_def_path(tcx, scrut)
            ));
        }
        out.push(HoverEntry::new(
            span,
            HoverInfo {
                title: format!("{kind} {}", short_name(&name)),
                dtt_type: Some(dtt_type),
                normalized: None,
                detail: (!detail.is_empty()).then(|| detail.trim_end().to_string()),
                span: None,
            },
        ));
    }
    out
}

/// Normalize `ty` in `param_env` and render it, returning `None` on error types.
fn normalized_term<'tcx>(
    tcx: TyCtxt<'tcx>,
    param_env: ParamEnv<'tcx>,
    ty: Ty<'tcx>,
) -> Option<String> {
    let normalized = compat::normalize_ty(tcx, param_env, ty);
    if normalized.references_error() {
        None
    } else {
        Some(pretty::pretty_ty(tcx, normalized))
    }
}

/// Build hover entries and inlay hints for `ComputeBlock` `let` bindings,
/// `zfn` clause returns, and matching functions' scrutinee domains.
fn build_inlay_hints<'tcx>(
    tcx: TyCtxt<'tcx>,
    prog: &Program<'tcx>,
    hovers: &mut Vec<HoverEntry>,
) -> Vec<InlayHintInfo> {
    let mut hints = Vec::new();
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };

        for block in &zfn.blocks {
            let impl_did = block.impl_def_id.to_def_id();
            let param_env = compat::param_env(tcx, impl_did);
            for &let_name in &block.let_names {
                let Some((_, rhs_ty, rhs_span)) =
                    compat::impl_assoc_type(tcx, impl_did, let_name.as_str())
                else {
                    continue;
                };
                let Some(span) = span_of(tcx, rhs_span) else {
                    continue;
                };
                let normalized = normalized_term(tcx, param_env, rhs_ty);
                let dtt_type = inferred_type_in(tcx, param_env, rhs_ty);
                let label = match (&dtt_type, &normalized) {
                    (Some(ty), _) => format!(": {ty}"),
                    (None, Some(term)) => format!("= {term}"),
                    (None, None) => continue,
                };
                hovers.push(HoverEntry::new(
                    span.clone(),
                    HoverInfo {
                        title: format!("let {let_name}"),
                        dtt_type: dtt_type.clone(),
                        normalized: normalized.clone(),
                        detail: normalized
                            .as_ref()
                            .map(|term| format!("Reduces to `{term}`")),
                        span: None,
                    },
                ));
                hints.push(InlayHintInfo {
                    file: span.file,
                    line: span.line,
                    col: span.col,
                    label,
                    kind: "type".to_string(),
                    tooltip: normalized,
                });
            }
        }

        let mut compute_impls: Vec<rustc_hir::def_id::LocalDefId> = Vec::new();
        if let Some(im) = zfn.impl_compute {
            compute_impls.push(im);
        }
        compute_impls.extend(zfn.arms.iter().filter_map(|arm| arm.impl_compute_impl));
        for impl_local in compute_impls {
            let impl_did = impl_local.to_def_id();
            let Some((_, out_ty, out_span)) = compat::impl_assoc_type(tcx, impl_did, "_Ret")
            else {
                continue;
            };
            if matches!(compat::as_projection(out_ty), Some((did, _)) if {
                let p = tcx.parent(tcx.parent(did));
                let n = tcx.opt_item_name(p).map(|s| s.as_str().to_string());
                matches!(n.as_deref(), Some(s) if s.starts_with("_match_") || s.starts_with("_block_") || s.starts_with("_struct_"))
            }) {
                continue;
            }
            let Some(span) = span_of(tcx, out_span) else {
                continue;
            };
            let param_env = compat::param_env(tcx, impl_did);
            let normalized = normalized_term(tcx, param_env, out_ty);
            let dtt_type = inferred_type_in(tcx, param_env, out_ty);
            let label = match (&dtt_type, &normalized) {
                (Some(ty), _) => format!(": {ty}"),
                (None, Some(term)) => format!("= {term}"),
                (None, None) => continue,
            };
            hovers.push(HoverEntry::new(
                span.clone(),
                HoverInfo {
                    title: "return".to_string(),
                    dtt_type: dtt_type.clone(),
                    normalized: normalized.clone(),
                    detail: normalized.as_ref().map(|term| format!("Returns `{term}`")),
                    span: None,
                },
            ));
            hints.push(InlayHintInfo {
                file: span.file,
                line: span.line,
                col: span.col,
                label,
                kind: "type".to_string(),
                tooltip: normalized,
            });
        }

        if matches!(zfn.kind, ZfnKind::NestedMatch { .. }) {
            continue;
        }
        let Some(scrut_dom) = zfn.scrut_dom else {
            continue;
        };
        let Some(span) = span_of(tcx, zfn.span) else {
            continue;
        };
        let dom_name = compat::clean_def_path(tcx, scrut_dom);
        let atbs: Vec<String> = zfn
            .match_atbs
            .iter()
            .map(|index| format!("{index} = ..."))
            .collect();
        let mut label = format!(": {dom_name}::AsTrait");
        if !atbs.is_empty() {
            label.push('<');
            label.push_str(&atbs.join(", "));
            label.push('>');
        }
        hints.push(InlayHintInfo {
            file: span.file,
            line: span.line,
            col: span.col,
            label,
            kind: "parameter".to_string(),
            tooltip: Some(format!("Inferred match domain `{dom_name}`")),
        });
    }
    hints
}

/// Build the domain arm suggestion table.
fn build_domains<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<DomainArms> {
    let mut out = Vec::new();
    for domain in prog.domains.values() {
        match domain {
            Domain::Zenum(z) => {
                let name = compat::clean_def_path(tcx, z.mod_id);
                let indices: Vec<String> =
                    z.indices.iter().map(|s| s.to_string()).collect();
                let arms: Vec<String> = z
                    .ctors
                    .iter()
                    .map(|ctor| checks::ctor_skeleton(tcx, ctor))
                    .collect();
                let atb = if indices.is_empty() {
                    String::new()
                } else {
                    format!(
                        ", {}",
                        indices
                            .iter()
                            .map(|index| format!("{index} = ..."))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                };
                let hint = format!("{name}::AsTrait<...{atb}>");
                let snippet = format!(
                    "match <scrutinee> as {hint} {{\n    {},\n}}",
                    arms.join(",\n    ")
                );
                out.push(DomainArms {
                    domain: name,
                    indices,
                    arms,
                    scrutinee_hint: Some(hint),
                    snippet,
                });
            }
            Domain::Zstruct(s) => {
                let name = compat::clean_def_path(tcx, s.mod_id);
                let arm = format!("{name}::Data<..., I: {name}::Interface<...>> => ...");
                let hint = format!("{name}::AsTrait<...>");
                out.push(DomainArms {
                    domain: name,
                    indices: Vec::new(),
                    arms: vec![arm.clone()],
                    scrutinee_hint: Some(hint.clone()),
                    snippet: format!("match <scrutinee> as {hint} {{\n    {arm},\n}}"),
                });
            }
            Domain::DeclZfn(d) => {
                let name = compat::clean_def_path(tcx, d.mod_id);
                let arm = format!("{name}::Lambda<..., I: {name}::Interface<...>> => ...");
                let hint = format!("{name}::AsTrait<...>");
                out.push(DomainArms {
                    domain: name,
                    indices: Vec::new(),
                    arms: vec![arm.clone()],
                    scrutinee_hint: Some(hint.clone()),
                    snippet: format!("match <scrutinee> as {hint} {{\n    {arm},\n}}"),
                });
            }
        }
    }
    out.sort_by(|a, b| a.domain.cmp(&b.domain));
    out
}

/// Walk a function's parent `_match_k` chain to its top-level function.
fn top_level<'a, 'tcx>(
    prog: &'a Program<'tcx>,
    zfn: &'a ZfnDef<'tcx>,
) -> &'a ZfnDef<'tcx> {
    let mut current = zfn;
    while let ZfnKind::NestedMatch { parent, .. } = current.kind {
        let Some(next) = prog.functions.get(&parent) else {
            break;
        };
        current = next;
    }
    current
}

/// Render ambient bindings from a function's `InputArgs` bundle struct.
fn ambient_bindings(tcx: TyCtxt<'_>, input_args: Option<DefId>) -> Vec<AmbientBinding> {
    let Some(input_args) = input_args else {
        return Vec::new();
    };
    let predicates = compat::predicates_of(tcx, input_args);
    let mut out = Vec::new();
    for param in &tcx.generics_of(input_args).own_params {
        if matches!(param.kind, ty::GenericParamDefKind::Lifetime)
            || param.name.as_str() == "Self"
        {
            continue;
        }
        let bound = predicates
            .iter()
            .find_map(|(clause, _)| {
                let ty::ClauseKind::Trait(predicate) = clause.kind().skip_binder() else {
                    return None;
                };
                let TyKind::Param(self_param) = predicate.self_ty().kind() else {
                    return None;
                };
                (self_param.index == param.index)
                    .then(|| pretty::pretty_trait_ref(tcx, predicate.trait_ref))
            })
            .unwrap_or_else(|| "Type".to_string());
        out.push(AmbientBinding {
            name: param.name.to_string(),
            bound,
        });
    }
    out
}

/// Constructors not covered by a matching function's compute arms.
fn missing_arms<'tcx>(prog: &Program<'tcx>, zfn: &ZfnDef<'tcx>) -> Vec<String> {
    let Some(domain_id) = zfn.scrut_dom else {
        return Vec::new();
    };
    let Some(Domain::Zenum(z)) = prog.domains.get(&domain_id) else {
        return Vec::new();
    };
    let Some((_, arms)) = crate::checks::match_source(prog, zfn) else {
        return Vec::new();
    };
    let seen: Vec<Symbol> = arms.iter().map(|arm| arm.name).collect();
    z.ctors
        .iter()
        .filter(|ctor| !seen.contains(&ctor.name))
        .map(|ctor| ctor.name.to_string())
        .collect()
}

/// Grow `span` so it also covers `other` when both live in the same file.
fn hull_span(mut span: SpanInfo, other: SpanInfo) -> SpanInfo {
    if !same_file(&span.file, &other.file) {
        return span;
    }
    if (other.line, other.col) < (span.line, span.col) {
        span.line = other.line;
        span.col = other.col;
    }
    let end = (span.end_line.max(span.line), span.end_col);
    let other_end = (other.end_line.max(other.line), other.end_col);
    if other_end > end {
        span.end_line = other.end_line.max(other.line);
        span.end_col = other.end_col;
    }
    span
}

/// Build the per-function goal table.
///
/// A generated `zfn` module's own span covers only its name (the macro emits
/// the module with the name's span), so the recorded span is the hull of the
/// name plus every arm, compute block, and struct literal of that function.
/// That makes the goal span the full surface range a cursor can sit in.
fn build_goals<'tcx>(tcx: TyCtxt<'tcx>, prog: &Program<'tcx>) -> Vec<GoalEntry> {
    let mut out = Vec::new();
    for &fn_id in &prog.local_fn_order {
        let Some(zfn) = prog.functions.get(&fn_id) else {
            continue;
        };
        let Some(mut span) = span_of(tcx, zfn.span) else {
            continue;
        };
        for arm in &zfn.arms {
            if let Some(arm_span) = span_of(tcx, arm.span) {
                span = hull_span(span, arm_span);
            }
        }
        if let Some(im) = zfn.impl_compute {
            if let Some(compute_span) = span_of(tcx, tcx.def_span(im)) {
                span = hull_span(span, compute_span);
            }
        }
        for block in &zfn.blocks {
            if let Some(block_span) = span_of(tcx, block.span) {
                span = hull_span(span, block_span);
            }
        }
        for lit in &zfn.struct_lits {
            if let Some(lit_span) = span_of(tcx, lit.span) {
                span = hull_span(span, lit_span);
            }
        }
        let top = top_level(prog, zfn);
        out.push(GoalEntry {
            file: span.file,
            start_line: span.line,
            start_col: span.col,
            end_line: span.end_line.max(span.line),
            end_col: span.end_col.max(span.col),
            enclosing_fn: compat::clean_def_path(tcx, top.mod_id),
            return_bound: top.out_assoc.and_then(|assoc| assoc_bound(tcx, assoc)),
            ambient_bindings: ambient_bindings(tcx, top.input_args),
            scrutinee_domain: zfn.scrut_dom.map(|id| compat::clean_def_path(tcx, id)),
            missing_arms: missing_arms(prog, zfn),
        });
    }
    out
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

