//! The in-process analysis service shared by the MCP server, the Phase 3.4
//! language server, and direct Rust callers.
//!
//! [`WorkspaceService`] resolves a Cargo package into a crate context, runs the
//! DTT compiler pass on worker threads, and caches the resulting analysis keyed
//! by a source fingerprint. Any edit on disk or via
//! [`WorkspaceService::with_overlay`] changes the fingerprint and triggers a
//! fresh analysis automatically.

mod context;
mod query;
mod types;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use types::{
    AmbientBinding, CheckCrateResult, CheckEqResult, CtorSummary, DeclZfnSummary, InspectGoalResult,
    NormalizeResult, ProgramSummary, SpanInfo, StructItemSummary, SuggestArmsResult, ZenumSummary,
    ZfnSummary, ZstructSummary,
};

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

    /// Run every DTT check over `package`.
    pub fn check_crate(&self, package: Option<&str>) -> Result<CheckCrateResult, String> {
        let analysis = self.analysis(package)?;
        Ok(CheckCrateResult {
            ok: analysis.ok,
            crate_name: analysis.crate_name.clone(),
            diagnostics: analysis.diagnostics.clone(),
        })
    }

    /// Normalize one type-level expression.
    pub fn normalize(
        &self,
        expr: &str,
        imports: &[String],
        package: Option<&str>,
    ) -> Result<NormalizeResult, String> {
        let ctx = self.context(package)?;
        let overlays = self.overlays();
        query::normalize(&ctx, &overlays, expr, imports)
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
            }),
        }
    }

    /// Resolve one package context, caching it while it remains fresh.
    fn context(&self, package: Option<&str>) -> Result<CrateContext, String> {
        let key = package_key(package);
        if let Some(context) = self.cached_context(&key) {
            return Ok(context);
        }
        let _guard = self
            .inner
            .context_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let output = Arc::new(query::analyze_crate(&ctx, &overlays)?);
        if let Some(analysis) = self.cached_analysis(&key) {
            return Ok(analysis);
        }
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
