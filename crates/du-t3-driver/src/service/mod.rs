//! The in-process analysis service shared by the MCP server, the Phase 3.4
//! language server, and direct Rust callers.
//!
//! [`WorkspaceService`] resolves a Cargo package into a crate context, runs the
//! DTT compiler pass on worker threads, and caches the resulting analysis keyed
//! by a source fingerprint. Any edit on disk or via
//! [`WorkspaceService::with_overlay`] changes the fingerprint and triggers a
//! fresh analysis automatically.

mod context;
mod deps;
mod extract;
mod process;
mod query;
mod source;
mod span_match;
mod types;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use types::{
    AmbientBinding, CargoCheckFullResult, CheckCrateResult, CheckEqResult, CrateSummary,
    CtorSummary, DeclZfnSummary, DefinitionResult, EvalResult, FillHoleResult, GoalView,
    HoleContextEntry, HoleInfoView, HoleSiteView, HoverInfo, InlayHintInfo, InspectGoalResult,
    ProgramSummary, SpanInfo, StructItemSummary, SuggestArmsResult, SuggestionsView, ZenumSummary,
    ZfnSummary, ZstructSummary,
};

pub use span_match::same_file;

use context::CrateContext;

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
    /// Cached analyses keyed by `(package key, source fingerprint)`.
    analyses: Mutex<HashMap<(String, u64), Arc<query::AnalysisOutput>>>,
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

    /// List the DTT program of `package`.
    pub fn list_program(&self, package: Option<&str>) -> Result<ProgramSummary, String> {
        let analysis = self.analysis(package)?;
        Ok(analysis.summary.clone())
    }

    /// Return all named typed holes (`?name`) in `package`, keyed by `"{fn_name}::{hole_name}"`.
    pub fn holes(&self, package: Option<&str>) -> Result<BTreeMap<String, HoleInfoView>, String> {
        let analysis = self.analysis(package)?;
        Ok(analysis.summary.holes.clone())
    }

    /// Run every DTT check and rustc analysis over `package`.
    pub fn check_crate(&self, package: Option<&str>) -> Result<CheckCrateResult, String> {
        let analysis = self.analysis(package)?;
        let rustc_errors = if analysis.has_rustc_errors {
            analysis.captured_errors.clone()
        } else {
            Vec::new()
        };
        Ok(CheckCrateResult {
            ok: analysis.ok,
            crate_name: analysis.crate_name.clone(),
            diagnostics: analysis.diagnostics.clone(),
            rustc_errors,
        })
    }

    /// Run a full `cargo check` through Cargo's manifest/target/build-script
    /// pipeline in `project_dir`, bounded by a wall-clock deadline
    /// (`timeout_secs`, falling back to `DU_T3_CARGO_CHECK_TIMEOUT_SECS`,
    /// default 600s) in its own Unix process group with concurrent stdout /
    /// stderr capture and a SIGTERM/SIGKILL group kill on expiry.
    ///
    /// When this process *is* the `cargo-du-t3` binary, the nested Cargo run
    /// gets `RUSTC_WORKSPACE_WRAPPER` set to the current executable so the
    /// full driver-verified pipeline runs; any other executable (a test
    /// harness, a bare MCP host) falls back to `DU_T3_WRAPPER_BIN` or a plain
    /// `cargo check` rather than pointing Cargo at a broken wrapper.
    pub fn cargo_check_full(
        &self,
        package: Option<&str>,
        timeout_secs: Option<u64>,
    ) -> Result<CargoCheckFullResult, String> {
        let project_dir = self.project_dir();
        let manifest = project_dir.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(format!("no Cargo.toml in {}", project_dir.display()));
        }
        let timeout = Duration::from_secs(
            timeout_secs
                .filter(|secs| *secs > 0)
                .unwrap_or_else(|| process::env_timeout_secs("DU_T3_CARGO_CHECK_TIMEOUT_SECS", 600)),
        );

        let mut cmd = std::process::Command::new(context::cargo_bin());
        cmd.arg("check").arg("--manifest-path").arg(&manifest);
        if let Some(package) = package {
            cmd.arg("-p").arg(package);
        }
        cmd.current_dir(project_dir);
        match std::env::current_exe() {
            Ok(exe)
                if exe
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| stem == "cargo-du-t3") =>
            {
                cmd.env("RUSTC_WORKSPACE_WRAPPER", exe);
            }
            Ok(_) => {
                if let Ok(wrapper) = std::env::var("DU_T3_WRAPPER_BIN") {
                    if !wrapper.trim().is_empty() {
                        cmd.env("RUSTC_WORKSPACE_WRAPPER", wrapper);
                    }
                }
            }
            Err(err) => {
                return Err(format!("cannot resolve the current executable: {err}"));
            }
        }

        let run = process::run_bounded(&mut cmd, timeout)
            .map_err(|err| format!("cannot run cargo check: {err}"))?;
        if run.timed_out {
            let stderr = run.stderr_tail.trim();
            return Err(format!(
                "cargo check timed out after {}s and was killed:\n{stderr}",
                timeout.as_secs()
            ));
        }
        Ok(CargoCheckFullResult {
            ok: run.success(),
            exit_code: run.exit_code,
            stdout_tail: process::tail_text(&run.stdout),
            stderr_tail: run.stderr_tail,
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

    /// Suggest the paste-ready arms of `domain`.
    pub fn suggest_arms(
        &self,
        domain: &str,
        package: Option<&str>,
    ) -> Result<SuggestArmsResult, String> {
        let analysis = self.analysis(package)?;
        let found = analysis
            .domains
            .iter()
            .find(|candidate| candidate.domain == domain)
            .or_else(|| {
                analysis.domains.iter().find(|candidate| {
                    candidate
                        .domain
                        .rsplit("::")
                        .next()
                        .is_some_and(|short| short == domain)
                        || candidate.domain.ends_with(&format!("::{domain}"))
                })
            })
            .ok_or_else(|| format!("unknown DTT domain `{domain}`"))?;
        Ok(SuggestArmsResult {
            domain: found.domain.clone(),
            indices: found.indices.clone(),
            scrutinee_hint: found.scrutinee_hint.clone(),
            arms: found.arms.clone(),
            snippet: found.snippet.clone(),
        })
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
        let chosen = if exact.len() == 1 {
            exact[0]
        } else if exact.len() > 1 {
            exact[0]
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
                [] => return Err(format!("unknown DTT definition `{name}`")),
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
        Ok(DefinitionResult {
            name: item_name.clone(),
            kind: (*kind).to_string(),
            span: snippet_span,
            source: snippet,
        })
    }

    /// Speculatively substitute `expr` for a named typed hole (`?name`) inside
    /// an in-memory overlay, re-run the DTT verifier, and optionally write the
    /// result to disk when `apply == true` and the fill introduces zero
    /// non-hole errors.
    pub fn fill_hole(
        &self,
        hole: &str,
        expr: &str,
        apply: bool,
        package: Option<&str>,
    ) -> Result<FillHoleResult, String> {
        let ctx = self.context(package)?;
        let analysis = self.analysis(package)?;
        let query = hole.trim().trim_start_matches('?');
        if query.is_empty() {
            return Err("hole name cannot be empty".to_string());
        }

        let (hole_key, info) = if let Some((k, v)) = analysis.summary.holes.get_key_value(query) {
            (k.clone(), v.clone())
        } else {
            let suffix = format!("::{query}");
            let matched: Vec<(&String, &HoleInfoView)> = analysis
                .summary
                .holes
                .iter()
                .filter(|(k, v)| k.ends_with(&suffix) || v.name == query)
                .collect();
            match matched.as_slice() {
                [] => return Err(format!("unknown named typed hole `{hole}`")),
                [(k, v)] => ((*k).clone(), (*v).clone()),
                many => {
                    let keys: Vec<&str> = many.iter().map(|(k, _)| k.as_str()).collect();
                    return Err(format!(
                        "ambiguous hole name `{hole}`; matches: {}",
                        keys.join(", ")
                    ));
                }
            }
        };

        let span = info
            .span
            .clone()
            .ok_or_else(|| format!("hole `{hole_key}` has no recorded source span"))?;
        let original = self
            .source_text(&span.file)
            .ok_or_else(|| format!("cannot read source file `{}`", span.file))?;
        let updated = source::splice_span(&original, &span, expr)?;

        let file_path = self.resolve_overlay_path(Path::new(&span.file));
        let mut speculative_overlays = self.overlays();
        speculative_overlays.insert(file_path.clone(), updated.clone());

        let checked = query::analyze_crate(&ctx, &speculative_overlays)?;
        let mut errors: Vec<crate::diag::DttDiagnostic> = checked
            .diagnostics
            .iter()
            .filter(|d| {
                d.severity == crate::diag::Severity::Error
                    && d.kind != crate::diag::DiagKind::TypedHole
            })
            .cloned()
            .collect();
        if errors.is_empty() && checked.has_rustc_errors {
            let detail = checked
                .captured_errors
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("; ");
            let message = if detail.is_empty() {
                "replacement failed Rust parsing or name resolution".to_string()
            } else {
                detail
            };
            errors.push(crate::diag::DttDiagnostic {
                kind: crate::diag::DiagKind::InferTypeMismatch,
                severity: crate::diag::Severity::Error,
                message,
                span: Some(span.clone()),
                expected: None,
                found: None,
                help: None,
                notes: Vec::new(),
                suggestion: None,
            });
        }
        let typechecks = errors.is_empty();

        let applied = if apply && typechecks {
            std::fs::write(&file_path, &updated)
                .map_err(|err| format!("cannot write `{}`: {err}", file_path.display()))?;
            self.clear_overlay(&file_path);
            true
        } else {
            false
        };

        Ok(FillHoleResult {
            hole: hole_key,
            replacement: expr.to_string(),
            file: span.file.clone(),
            span,
            typechecks,
            crate_ok: checked.ok,
            applied,
            errors,
            remaining_holes: checked.summary.holes,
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
    ///
    /// The lookup prefers an innermost recorded hover span (a `let` binding or
    /// a clause return inside a function definition), then attempts a live
    /// normalization of the DTT expression under the cursor, and finally falls
    /// back to the enclosing `zfn` goal context.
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

    /// Return a cached analysis for `key`, if one exists.
    fn cached_analysis(&self, key: &(String, u64)) -> Option<Arc<query::AnalysisOutput>> {
        let analyses = self
            .inner
            .analyses
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        analyses.get(key).cloned()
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

/// Extract a DTT expression (a path plus a balanced angle-bracket argument
/// list) that contains the 1-based `col` on `line`.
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
