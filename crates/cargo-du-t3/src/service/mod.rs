//! The in-process analysis service shared by the MCP server, the language
//! server, CLI queries, and direct Rust callers.
//!
//! [`WorkspaceService`] resolves a Cargo package into a crate context, runs the
//! DTT compiler pass on worker threads, and caches the resulting analysis keyed
//! by a source fingerprint. Any edit on disk or via
//! [`WorkspaceService::with_overlay`] changes the fingerprint and triggers a
//! fresh analysis automatically.

mod analysis;
mod context;
mod deps;
mod domain;
mod extract;
mod holes;
mod process;
mod query;
mod source;
mod span_match;
mod types;
mod verify;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use analysis::{AnalysisFileEntry, AnalysisResult, AnalysisStage};
pub use types::{
    AmbientBinding, AttachmentDetail, CargoVerifyMode, CargoVerifyResult, CheckEqResult,
    CheckResult, CtorFieldDetail, CtorSummary, DeclZfnSummary, DefinitionResult, DomainCtorDetail,
    DomainDetail, DomainItemDetail, DomainZfnDetail, EvalResult, FillHoleEntry, FillHolesResult,
    FindByTypeResult, GoalView, HoleContextEntry, HoleInfoView, HoleListItem, HoleSiteView,
    HolesSummary, HoverInfo, InlayHintInfo, InspectGoalResult, InspectHoleResult,
    ListDomainResult, ListHolesResult, ListProgramResult, MatchableBinding, ModuleCount,
    PiInputDetail, PiSignatureDetail, ProgramCounts, ProgramItem, ProgramSummary, SearchEntry,
    SearchParam, SpanInfo, StructItemSummary, SuggestArmsResult, SuggestionsView, ZenumSummary,
    ZfnSummary, ZstructSummary,
};

pub use span_match::same_file;

use context::CrateContext;
use domain::ModuleAccumulator;

/// The shared in-process analysis service.
#[derive(Clone)]
pub struct WorkspaceService {
    /// Shared service state.
    inner: Arc<ServiceInner>,
}

/// Shared service state.
struct ServiceInner {
    /// Project directory used for Cargo context resolution.
    project_dir: PathBuf,
    /// Unsaved buffers overriding on-disk sources.
    overlays: Mutex<BTreeMap<PathBuf, String>>,
    /// Cached compilation contexts keyed by package key.
    contexts: Mutex<HashMap<String, CrateContext>>,
    /// Serializes context resolution (which may run `cargo check`).
    context_lock: Mutex<()>,
    /// Serializes crate analysis misses so concurrent callers share cached work.
    analysis_lock: Mutex<()>,
    /// Cached full analyses keyed by `(package key, source fingerprint)`.
    analyses: Mutex<HashMap<(String, u64), Arc<query::AnalysisOutput>>>,
    /// Cached lightweight check results keyed by `(package, fingerprint, include_holes)`.
    checks: Mutex<HashMap<(String, u64, bool), Arc<query::CheckAnalysis>>>,
}

impl WorkspaceService {
    /// Create a service rooted at `project_dir`.
    pub fn new(project_dir: PathBuf) -> Self {
        let project_dir = std::fs::canonicalize(&project_dir).unwrap_or(project_dir);
        Self {
            inner: Arc::new(ServiceInner {
                project_dir,
                overlays: Mutex::new(BTreeMap::new()),
                contexts: Mutex::new(HashMap::new()),
                context_lock: Mutex::new(()),
                analysis_lock: Mutex::new(()),
                analyses: Mutex::new(HashMap::new()),
                checks: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The project directory this service analyzes.
    pub fn project_dir(&self) -> &Path {
        &self.inner.project_dir
    }

    /// Install an in-memory overlay for `file`.
    pub fn with_overlay(&self, file: PathBuf, content: String) {
        let key = self.resolve_overlay_path(&file);
        let mut overlays = self
            .inner
            .overlays
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        overlays.insert(key, content);
    }

    /// Remove any in-memory overlay for `file`.
    pub fn clear_overlay(&self, file: &Path) {
        let key = self.resolve_overlay_path(file);
        let mut overlays = self
            .inner
            .overlays
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        overlays.remove(&key);
        overlays.remove(file);
    }

    /// Return the resolved `rustc` arguments for the root package.
    pub fn rustc_args_for_root(&self) -> Result<Vec<String>, String> {
        Ok(self.context(None)?.rustc_args.clone())
    }

    /// Run `f` against a fresh `TyCtxt` and collected [`crate::program::Program`]
    /// using an explicit `rustc_args` vector. When `dump_macro_ir` is true, sets
    /// `DU_T3_DUMP_IR=1` so `du_t3::program!` emits `Dtt::MacroIrMeta` marker modules.
    pub(crate) fn run_with_rustc_args<R, F>(
        &self,
        dump_macro_ir: bool,
        rustc_args: &[String],
        f: F,
    ) -> Result<R, String>
    where
        R: Send + 'static,
        F: for<'tcx> FnOnce(rustc_middle::ty::TyCtxt<'tcx>, &crate::program::Program<'tcx>) -> R
            + Send
            + 'static,
    {
        let prev_dump_ir = dump_macro_ir.then(|| std::env::var_os("DU_T3_DUMP_IR"));
        if dump_macro_ir {
            unsafe {
                std::env::set_var("DU_T3_DUMP_IR", "1");
            }
        }
        let res = crate::run_with_program(rustc_args, f)
            .ok_or_else(|| "failed to collect DTT program for crate".to_string());
        if let Some(prev) = prev_dump_ir {
            unsafe {
                match prev {
                    Some(v) => std::env::set_var("DU_T3_DUMP_IR", v),
                    None => std::env::remove_var("DU_T3_DUMP_IR"),
                }
            }
        }
        res
    }

    /// Run `f` against a fresh `TyCtxt` and collected [`crate::program::Program`]
    /// for the root package, appending `extra_rustc_args` to the invocation.
    /// When `dump_macro_ir` is true, sets `DU_T3_DUMP_IR=1` so `du_t3::program!`
    /// emits `Dtt::MacroIrMeta` marker modules.
    pub fn run_with_program_args<R, F>(
        &self,
        dump_macro_ir: bool,
        extra_rustc_args: &[String],
        f: F,
    ) -> Result<R, String>
    where
        R: Send + 'static,
        F: for<'tcx> FnOnce(rustc_middle::ty::TyCtxt<'tcx>, &crate::program::Program<'tcx>) -> R
            + Send
            + 'static,
    {
        let ctx = self.context(None)?;
        let mut args: Vec<String> =
            Vec::with_capacity(ctx.rustc_args.len() + extra_rustc_args.len());
        args.extend(extra_rustc_args.iter().cloned());
        args.extend(ctx.rustc_args.iter().cloned());
        self.run_with_rustc_args(dump_macro_ir, &args, f)
    }

    /// Return a scoped, grouped program index for `package`.
    pub fn list_program(
        &self,
        file: Option<&str>,
        module: Option<&str>,
        kind: Option<&str>,
        package: Option<&str>,
    ) -> Result<ListProgramResult, String> {
        let analysis = self.analysis(package)?;
        let summary = &analysis.summary;
        let counts = ProgramCounts {
            zenums: summary.zenums.len(),
            zstructs: summary.zstructs.len(),
            decl_zfns: summary.decl_zfns.len(),
            zfns: summary.zfns.len(),
            holes: summary.holes.len(),
        };
        let kind_filter = kind
            .map(|k| k.trim().to_ascii_lowercase().replace([' ', '-'], "_"))
            .filter(|k| !k.is_empty() && k != "all" && k != "*");
        let module_filter = module.map(str::trim).filter(|m| !m.is_empty());
        let file_filter = file.map(str::trim).filter(|f| !f.is_empty());
        let matches_module = |item_module: &str| {
            module_filter.is_none_or(|filter| {
                item_module == filter || item_module.ends_with(&format!("::{filter}"))
            })
        };
        let matches_file = |span: &Option<SpanInfo>| {
            file_filter.is_none_or(|filter| {
                span.as_ref()
                    .is_some_and(|span| same_file(&span.file, filter))
            })
        };

        let mut modules = ModuleAccumulator::new();
        let mut items = Vec::new();
        for z in &summary.zenums {
            let module = domain::item_module(&z.name);
            modules.add(&module, "zenum", 0);
            if kind_filter.as_deref().is_none_or(|k| k == "zenum")
                && matches_module(&module)
                && matches_file(&z.span)
            {
                items.push(ProgramItem {
                    name: z.name.clone(),
                    kind: "zenum".to_string(),
                    module,
                    params: z.params.clone(),
                    return_bound: None,
                    holes: 0,
                    span: z.span.clone(),
                });
            }
        }
        for s in &summary.zstructs {
            let module = domain::item_module(&s.name);
            modules.add(&module, "zstruct", 0);
            if kind_filter.as_deref().is_none_or(|k| k == "zstruct")
                && matches_module(&module)
                && matches_file(&s.span)
            {
                items.push(ProgramItem {
                    name: s.name.clone(),
                    kind: "zstruct".to_string(),
                    module,
                    params: s.params.clone(),
                    return_bound: None,
                    holes: 0,
                    span: s.span.clone(),
                });
            }
        }
        for d in &summary.decl_zfns {
            let module = domain::item_module(&d.name);
            modules.add(&module, "decl_zfn", 0);
            if kind_filter
                .as_deref()
                .is_none_or(|k| k == "decl_zfn" || k == "declzfn" || k == "decl" || k == "pi")
                && matches_module(&module)
                && matches_file(&d.span)
            {
                items.push(ProgramItem {
                    name: d.name.clone(),
                    kind: "decl_zfn".to_string(),
                    module,
                    params: d.params.clone(),
                    return_bound: d.return_bound.clone(),
                    holes: 0,
                    span: d.span.clone(),
                });
            }
        }
        for z in &summary.zfns {
            let module = domain::item_module(&z.name);
            let holes = z.holes.len();
            modules.add(&module, "zfn", holes);
            if kind_filter.as_deref().is_none_or(|k| k == "zfn")
                && matches_module(&module)
                && matches_file(&z.span)
            {
                items.push(ProgramItem {
                    name: z.name.clone(),
                    kind: "zfn".to_string(),
                    module,
                    params: z.params.clone(),
                    return_bound: z.return_bound.clone(),
                    holes,
                    span: z.span.clone(),
                });
            }
        }
        items.sort_by(|a, b| (&a.kind, &a.name).cmp(&(&b.kind, &b.name)));
        Ok(ListProgramResult {
            crate_name: summary.crate_name.clone(),
            counts,
            modules: modules.into_vec(),
            items,
        })
    }

    /// Run the DTT checks with non-hole errors first, optionally including
    /// typed-hole diagnostics, plus a compact holes summary.
    pub fn check(
        &self,
        file: Option<&str>,
        include_holes: bool,
        max_errors: usize,
        package: Option<&str>,
    ) -> Result<CheckResult, String> {
        let (crate_name, ok, all_diagnostics, holes_summary, rustc_errors) = if include_holes {
            let analysis = self.analysis(package)?;
            let rustc_errors = if analysis.has_rustc_errors || !analysis.captured_errors.is_empty() {
                analysis.captured_errors.clone()
            } else {
                Vec::new()
            };
            (
                analysis.crate_name.clone(),
                analysis.ok,
                analysis.diagnostics.clone(),
                holes::holes_summary_from_views(&analysis.summary.holes),
                rustc_errors,
            )
        } else {
            let check = self.check_analysis(package, false)?;
            let rustc_errors = if check.has_rustc_errors || !check.captured_errors.is_empty() {
                check.captured_errors.clone()
            } else {
                Vec::new()
            };
            (
                check.crate_name.clone(),
                check.ok,
                check.diagnostics.clone(),
                holes::holes_summary_from_spans(&check.hole_spans),
                rustc_errors,
            )
        };
        let keep_file = |diag: &crate::diag::DttDiagnostic| {
            file.is_none_or(|file| {
                diag.span
                    .as_ref()
                    .is_some_and(|span| same_file(&span.file, file))
            })
        };
        let mut errors: Vec<_> = all_diagnostics
            .iter()
            .filter(|d| {
                keep_file(d)
                    && d.kind != crate::diag::DiagKind::TypedHole
                    && d.severity == crate::diag::Severity::Error
            })
            .cloned()
            .collect();
        let warnings: Vec<_> = all_diagnostics
            .iter()
            .filter(|d| {
                keep_file(d)
                    && d.kind != crate::diag::DiagKind::TypedHole
                    && d.severity != crate::diag::Severity::Error
            })
            .cloned()
            .collect();
        let typed_holes: Vec<_> = all_diagnostics
            .iter()
            .filter(|d| {
                keep_file(d)
                    && d.kind == crate::diag::DiagKind::TypedHole
            })
            .cloned()
            .collect();
        let total_errors = errors.len();
        let cap = if max_errors == 0 { usize::MAX } else { max_errors };
        let truncated = total_errors > cap;
        errors.truncate(cap);
        let mut diagnostics = errors;
        diagnostics.extend(warnings);
        if include_holes {
            diagnostics.extend(typed_holes);
        }
        Ok(CheckResult {
            ok,
            crate_name,
            diagnostics,
            total_errors,
            truncated,
            holes_summary,
            rustc_errors,
        })
    }

    /// Evaluate one type-level expression to its normal form and inferred type.
    pub fn eval(
        &self,
        expr: &str,
        imports: &[String],
        package: Option<&str>,
    ) -> Result<EvalResult, String> {
        let ctx = self.context(package)?;
        let overlays = self.overlays();
        query::eval(&ctx, &overlays, expr, imports)
    }

    /// Decide definitional equality between two type-level expressions.
    pub fn check_eq(
        &self,
        lhs: &str,
        rhs: &str,
        imports: &[String],
        package: Option<&str>,
    ) -> Result<CheckEqResult, String> {
        let ctx = self.context(package)?;
        let overlays = self.overlays();
        query::check_eq(&ctx, &overlays, lhs, rhs, imports)
    }

    /// Return the original surface source snippet defining `name` (any local
    /// `zenum`, `zstruct`, `decl zfn`, `zfn`, or named `?hole`).
    pub fn show_definition(
        &self,
        name: &str,
        package: Option<&str>,
    ) -> Result<DefinitionResult, String> {
        let analysis = self.analysis(package)?;
        let query = name.trim().trim_start_matches('?');
        if query.is_empty() {
            return Err("definition name cannot be empty".to_string());
        }

        let mut candidates: Vec<(String, &'static str, SpanInfo)> = Vec::new();
        for z in &analysis.summary.zenums {
            if let Some(span) = &z.span {
                candidates.push((z.name.clone(), "zenum", span.clone()));
            }
        }
        for s in &analysis.summary.zstructs {
            if let Some(span) = &s.span {
                candidates.push((s.name.clone(), "zstruct", span.clone()));
            }
        }
        for d in &analysis.summary.decl_zfns {
            if let Some(span) = &d.span {
                candidates.push((d.name.clone(), "decl_zfn", span.clone()));
            }
        }
        for f in &analysis.summary.zfns {
            if let Some(span) = &f.span {
                candidates.push((f.name.clone(), "zfn", span.clone()));
            }
        }
        for (key, h) in &analysis.summary.holes {
            if let Some(span) = &h.span {
                candidates.push((key.clone(), "hole", span.clone()));
            }
        }

        let exact: Vec<_> = candidates
            .iter()
            .filter(|(n, _, _)| n == query)
            .collect();
        let chosen = if let Some(first) = exact.first() {
            *first
        } else {
            let suffix = format!("::{query}");
            let matched: Vec<_> = candidates
                .iter()
                .filter(|(n, _, _)| {
                    n.ends_with(&suffix)
                        || n.rsplit("::").next().is_some_and(|short| short == query)
                })
                .collect();
            match matched.as_slice() {
                [] => {
                    if let Some(dom) = analysis
                        .domain_details
                        .iter()
                        .find(|d| domain::name_matches(&d.name, query))
                    {
                        return Err(format!(
                            "`{}` is an upstream {} defined outside the local crate; \
                             call `list_domain` with `{}` to inspect its constructors, items, \
                             macros, and zfns",
                            dom.name, dom.kind, dom.name
                        ));
                    }
                    if let Some(entry) = analysis
                        .search_entries
                        .iter()
                        .find(|e| !e.is_local && domain::name_matches(&e.name, query))
                    {
                        let params = entry
                            .params
                            .iter()
                            .map(|p| format!("{}: {}", p.name, p.bound))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let ret = entry
                            .return_bound
                            .as_deref()
                            .map(|r| format!(" -> {r}"))
                            .unwrap_or_default();
                        return Err(format!(
                            "`{}` is an upstream {} (`<{params}>{ret}`) defined outside the local \
                             crate; use `list_domain` or `find_by_type` to inspect upstream items",
                            entry.name, entry.kind
                        ));
                    }
                    return Err(format!("unknown DTT definition `{name}`"));
                }
                [one] => *one,
                many => {
                    let names: Vec<&str> = many.iter().map(|(n, _, _)| n.as_str()).collect();
                    return Err(format!(
                        "ambiguous DTT definition `{name}`; matches: {}",
                        names.join(", ")
                    ));
                }
            }
        };

        let (item_name, kind, raw_span) = chosen;
        let text = self.source_text(&raw_span.file).ok_or_else(|| {
            format!(
                "cannot read source file `{}` for `{item_name}`",
                raw_span.file
            )
        })?;
        let (snippet_span, snippet) = source::extract_definition_snippet(&text, raw_span, kind);
        let imports = source::enclosing_program_imports(&text, raw_span);
        Ok(DefinitionResult {
            name: item_name.clone(),
            kind: (*kind).to_string(),
            span: snippet_span,
            source: snippet,
            imports,
        })
    }

    /// Inspect the proof goal at `file:line:col`.
    pub fn inspect_goal(
        &self,
        file: &str,
        line: usize,
        col: usize,
        package: Option<&str>,
    ) -> Result<InspectGoalResult, String> {
        let analysis = self.analysis(package)?;
        let diagnostics = query::diagnostics_at(&analysis.diagnostics, file, line, col);
        match query::goal_at(&analysis.goals, file, line, col) {
            Some(goal) => Ok(InspectGoalResult {
                file: file.to_string(),
                line,
                col,
                enclosing_fn: Some(goal.enclosing_fn.clone()),
                return_bound: goal.return_bound.clone(),
                ambient_bindings: goal.ambient_bindings.clone(),
                scrutinee_domain: goal.scrutinee_domain.clone(),
                missing_arms: goal.missing_arms.clone(),
                diagnostics_at_cursor: diagnostics,
                holes: goal.holes.clone(),
            }),
            None => Ok(InspectGoalResult {
                file: file.to_string(),
                line,
                col,
                enclosing_fn: None,
                return_bound: None,
                ambient_bindings: Vec::new(),
                scrutinee_domain: None,
                missing_arms: Vec::new(),
                diagnostics_at_cursor: diagnostics,
                holes: BTreeMap::new(),
            }),
        }
    }

    /// Rich hover information at `file:line:col`.
    pub fn hover(
        &self,
        file: &str,
        line: usize,
        col: usize,
        package: Option<&str>,
    ) -> Result<Option<HoverInfo>, String> {
        let analysis = self.analysis(package)?;
        if let Some(entry) = hover_at(&analysis.hovers, file, line, col) {
            return Ok(Some(entry.info.clone()));
        }
        if let Some(expr) = self.expression_at(file, line, col) {
            if let Ok(evaluated) = self.eval(&expr, &[], package) {
                if evaluated.ok {
                    return Ok(Some(HoverInfo {
                        title: format!("`{expr}`"),
                        dtt_type: evaluated.inferred_type,
                        normalized: evaluated.normalized,
                        detail: None,
                        span: None,
                    }));
                }
            }
        }
        if let Some(goal) = query::goal_at(&analysis.goals, file, line, col) {
            let mut detail = String::new();
            if !goal.ambient_bindings.is_empty() {
                detail.push_str("Ambient bindings:\n");
                for binding in &goal.ambient_bindings {
                    detail.push_str(&format!("- `{}: {}`\n", binding.name, binding.bound));
                }
            }
            if let Some(scrutinee) = &goal.scrutinee_domain {
                detail.push_str(&format!("Scrutinee domain: `{scrutinee}`\n"));
            }
            if !goal.missing_arms.is_empty() {
                detail.push_str(&format!("Missing arms: {}\n", goal.missing_arms.join(", ")));
            }
            return Ok(Some(HoverInfo {
                title: goal.enclosing_fn.clone(),
                dtt_type: goal.return_bound.clone(),
                normalized: None,
                detail: (!detail.is_empty()).then(|| detail.trim_end().to_string()),
                span: None,
            }));
        }
        Ok(None)
    }

    /// Inlay hints for `file` whose line lies in `start_line..=end_line`
    /// (1-based, inclusive).
    pub fn inlay_hints(
        &self,
        file: &str,
        start_line: usize,
        end_line: usize,
        package: Option<&str>,
    ) -> Result<Vec<InlayHintInfo>, String> {
        let analysis = self.analysis(package)?;
        let low = start_line.min(end_line);
        let high = start_line.max(end_line);
        Ok(analysis
            .inlay_hints
            .iter()
            .filter(|hint| {
                query::same_file(&hint.file, file) && low <= hint.line && hint.line <= high
            })
            .cloned()
            .collect())
    }

    /// Read the active text of `file` (overlay first, then disk).
    pub fn source_text(&self, file: &str) -> Option<String> {
        let path = self.resolve_overlay_path(Path::new(file));
        let overlays = self.overlays();
        if let Some(text) = overlays.get(&path) {
            return Some(text.clone());
        }
        std::fs::read_to_string(&path).ok()
    }

    /// Extract the DTT expression under `(line, col)` from the active text.
    fn expression_at(&self, file: &str, line: usize, col: usize) -> Option<String> {
        let text = self.source_text(file)?;
        let line_text = text.lines().nth(line.checked_sub(1)?)?;
        expression_in_line(line_text, col)
    }

    /// Resolve one package context, caching it while it remains fresh.
    fn context(&self, package: Option<&str>) -> Result<CrateContext, String> {
        let key = package_key(package);
        if let Some(context) = self.cached_context(&key) {
            return Ok(context);
        }
        let _guard = crate::try_lock_with_timeout(
            &self.inner.context_lock,
            crate::lock_timeout(),
            "cargo context resolution",
        )?;
        if let Some(context) = self.cached_context(&key) {
            return Ok(context);
        }
        let context = context::resolve(&self.inner.project_dir, package)?;
        let mut contexts = self
            .inner
            .contexts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        contexts.insert(key, context.clone());
        Ok(context)
    }

    /// Return a fresh cached context for `key`, if one exists.
    fn cached_context(&self, key: &str) -> Option<CrateContext> {
        let contexts = self
            .inner
            .contexts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        contexts
            .get(key)
            .filter(|context| context.is_fresh())
            .cloned()
    }

    /// Snapshot the current overlay map.
    fn overlays(&self) -> BTreeMap<PathBuf, String> {
        let overlays = self
            .inner
            .overlays
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        overlays.clone()
    }

    /// Analyze one package, reusing a cached result while the source
    /// fingerprint is unchanged.
    fn analysis(&self, package: Option<&str>) -> Result<Arc<query::AnalysisOutput>, String> {
        let ctx = self.context(package)?;
        let overlays = self.overlays();
        let fingerprint = ctx.source_fingerprint(&overlays);
        let key = (package_key(package), fingerprint);
        if let Some(analysis) = self.cached_analysis(&key) {
            return Ok(analysis);
        }
        let _guard = crate::try_lock_with_timeout(
            &self.inner.analysis_lock,
            crate::lock_timeout(),
            "the DTT analysis pass",
        )?;
        if let Some(analysis) = self.cached_analysis(&key) {
            return Ok(analysis);
        }
        let output = Arc::new(query::analyze_crate(&ctx, &overlays)?);
        let mut analyses = self
            .inner
            .analyses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        analyses.retain(|(existing, _), _| existing != &key.0);
        analyses.insert(key, output.clone());
        drop(analyses);
        Ok(output)
    }

    /// Return a cached full analysis for `key`, if one exists.
    fn cached_analysis(&self, key: &(String, u64)) -> Option<Arc<query::AnalysisOutput>> {
        let analyses = self
            .inner
            .analyses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        analyses.get(key).cloned()
    }

    /// Run or reuse a lightweight check pass for `include_holes`.
    fn check_analysis(
        &self,
        package: Option<&str>,
        include_holes: bool,
    ) -> Result<Arc<query::CheckAnalysis>, String> {
        let ctx = self.context(package)?;
        let overlays = self.overlays();
        let fingerprint = ctx.source_fingerprint(&overlays);
        let key = (package_key(package), fingerprint, include_holes);
        if let Some(cached) = self
            .inner
            .checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&key)
            .cloned()
        {
            return Ok(cached);
        }
        let _guard = crate::try_lock_with_timeout(
            &self.inner.analysis_lock,
            crate::lock_timeout(),
            "the DTT check pass",
        )?;
        if let Some(cached) = self
            .inner
            .checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&key)
            .cloned()
        {
            return Ok(cached);
        }
        let output = Arc::new(query::analyze_check_crate(&ctx, &overlays, include_holes)?);
        let mut checks = self
            .inner
            .checks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        checks.retain(|(existing, _, mode), _| existing != &key.0 || *mode != key.2);
        checks.insert(key, output.clone());
        drop(checks);
        Ok(output)
    }

    /// Resolve an overlay path against the project directory.
    fn resolve_overlay_path(&self, file: &Path) -> PathBuf {
        let absolute = if file.is_absolute() {
            file.to_path_buf()
        } else {
            self.inner.project_dir.join(file)
        };
        std::fs::canonicalize(&absolute).unwrap_or(absolute)
    }
}

/// The cache key for a package selector.
fn package_key(package: Option<&str>) -> String {
    package.unwrap_or("").to_string()
}

/// Find the innermost recorded hover entry containing `(line, col)`.
fn hover_at<'a>(
    entries: &'a [query::HoverEntry],
    file: &str,
    line: usize,
    col: usize,
) -> Option<&'a query::HoverEntry> {
    let mut best: Option<&query::HoverEntry> = None;
    for entry in entries {
        if !query::same_file(&entry.file, file) {
            continue;
        }
        if !query::span_contains(
            entry.start_line,
            entry.start_col,
            entry.end_line,
            entry.end_col,
            line,
            col,
        ) {
            continue;
        }
        if best.is_none_or(|current| {
            (entry.start_line, entry.start_col) > (current.start_line, current.start_col)
                || ((entry.start_line, entry.start_col)
                    == (current.start_line, current.start_col)
                    && (entry.end_line, entry.end_col) < (current.end_line, current.end_col))
        }) {
            best = Some(entry);
        }
    }
    best
}

/// Whether `c` continues a Rust path segment.
fn is_path_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == ':'
}

/// The byte offset of the `index`-th character in `line`.
fn char_to_byte(line: &str, index: usize) -> usize {
    line.char_indices()
        .nth(index)
        .map(|(byte, _)| byte)
        .unwrap_or(line.len())
}

/// Find the byte offset of the `>` matching the `<` at `open_byte`, skipping
/// arrow tails (`->`, `=>`).
fn matching_angle_str(s: &str, open_byte: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_byte;
    while i < bytes.len() {
        match bytes[i] {
            b'<' if !(i > 0 && matches!(bytes[i - 1], b'-' | b'=')) => depth += 1,
            b'>' if !(i > 0 && matches!(bytes[i - 1], b'-' | b'=')) => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Extract a DTT expression (a path plus a balanced angle-bracket argument
/// list) that contains the 1-based `col` on `line`.
fn expression_in_line(line: &str, col: usize) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let cursor = col.saturating_sub(1).min(chars.len());
    let mut start = cursor;
    while start > 0 && is_path_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = cursor;
    while end < chars.len() && is_path_char(chars[end]) {
        end += 1;
    }
    if start == end {
        return None;
    }
    if end < chars.len() && chars[end] == '<' {
        let open_byte = char_to_byte(line, end);
        let close_byte = matching_angle_str(line, open_byte)?;
        end = line[..=close_byte].chars().count();
    }
    let expr: String = chars[start..end].iter().collect();
    let expr = expr.trim().to_string();
    if expr.contains("::") {
        Some(expr)
    } else {
        None
    }
}
