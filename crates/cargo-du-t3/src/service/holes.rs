//! Paginated hole listing, deep single-hole inspection, and one-pass batch
//! hole filling for the 13-tool service surface.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::diag::{DttDiagnostic, HoleInfoView, SpanInfo};

use super::query;
use super::source;
use super::types::{
    FillHoleEntry, FillHolesResult, HoleListItem, InspectHoleResult, ListHolesResult,
};
use super::WorkspaceService;

/// Resolve a hole key or unambiguous bare `?name` against a hole dictionary.
fn resolve_hole(
    holes: &BTreeMap<String, HoleInfoView>,
    hole: &str,
) -> Result<(String, HoleInfoView), String> {
    let query = hole.trim().trim_start_matches('?');
    if query.is_empty() {
        return Err("hole name cannot be empty".to_string());
    }
    if let Some((key, info)) = holes.get_key_value(query) {
        return Ok((key.clone(), info.clone()));
    }
    let suffix = format!("::{query}");
    let matched: Vec<(&String, &HoleInfoView)> = holes
        .iter()
        .filter(|(key, info)| key.ends_with(&suffix) || info.name == query)
        .collect();
    match matched.as_slice() {
        [] => Err(format!("unknown named typed hole `{hole}`")),
        [(key, info)] => Ok(((*key).clone(), (*info).clone())),
        many => {
            let keys: Vec<&str> = many.iter().map(|(key, _)| key.as_str()).collect();
            Err(format!(
                "ambiguous hole name `{hole}`; matches: {}",
                keys.join(", ")
            ))
        }
    }
}

/// Resolve a hole against the light baseline span table.
fn resolve_baseline_hole<'a>(
    holes: &'a [query::HoleSpan],
    hole: &str,
) -> Result<&'a query::HoleSpan, String> {
    let query = hole.trim().trim_start_matches('?');
    if query.is_empty() {
        return Err("hole name cannot be empty".to_string());
    }
    if let Some(found) = holes.iter().find(|h| h.key == query) {
        return Ok(found);
    }
    let suffix = format!("::{query}");
    let matched: Vec<&query::HoleSpan> = holes
        .iter()
        .filter(|h| h.key.ends_with(&suffix) || h.name == query)
        .collect();
    match matched.as_slice() {
        [] => Err(format!("unknown named typed hole `{hole}`")),
        [one] => Ok(*one),
        many => {
            let keys: Vec<&str> = many.iter().map(|h| h.key.as_str()).collect();
            Err(format!(
                "ambiguous hole name `{hole}`; matches: {}",
                keys.join(", ")
            ))
        }
    }
}

/// Whether `owner` matches an optional owner filter (short or qualified).
fn owner_matches(owner: &str, filter: &str) -> bool {
    owner == filter
        || owner
            .rsplit("::")
            .next()
            .is_some_and(|short| short == filter)
        || owner.ends_with(&format!("::{filter}"))
}

/// Build compact `HolesSummary` from hole views.
pub(crate) fn holes_summary_from_views(holes: &BTreeMap<String, HoleInfoView>) -> super::types::HolesSummary {
    let mut by_file: BTreeMap<String, usize> = BTreeMap::new();
    for info in holes.values() {
        if let Some(span) = &info.span {
            *by_file.entry(span.file.clone()).or_default() += 1;
        }
    }
    super::types::HolesSummary {
        total: holes.len(),
        by_file,
    }
}

/// Build compact `HolesSummary` from light hole spans.
pub(crate) fn holes_summary_from_spans(spans: &[query::HoleSpan]) -> super::types::HolesSummary {
    let mut by_file: BTreeMap<String, usize> = BTreeMap::new();
    for hole in spans {
        *by_file.entry(hole.span.file.clone()).or_default() += 1;
    }
    super::types::HolesSummary {
        total: spans.len(),
        by_file,
    }
}

impl WorkspaceService {
    /// Return every local named typed-hole view keyed by qualified hole key.
    pub fn hole_views(
        &self,
        package: Option<&str>,
    ) -> Result<BTreeMap<String, HoleInfoView>, String> {
        let analysis = self.analysis(package)?;
        Ok(analysis.summary.holes.clone())
    }

    /// Return a compact paginated named typed-hole index.
    pub fn list_holes(
        &self,
        file: Option<&str>,
        owner: Option<&str>,
        limit: usize,
        offset: usize,
        package: Option<&str>,
    ) -> Result<ListHolesResult, String> {
        let analysis = self.analysis(package)?;
        let mut all = Vec::new();
        for (key, info) in &analysis.summary.holes {
            if let Some(file) = file {
                let Some(span) = &info.span else {
                    continue;
                };
                if !super::same_file(&span.file, file) {
                    continue;
                }
            }
            if let Some(owner) = owner {
                if !owner_matches(&info.owner, owner) {
                    continue;
                }
            }
            let (file, line) = info
                .span
                .as_ref()
                .map(|s| (s.file.clone(), s.line))
                .unwrap_or_default();
            let expected = if info.goal.direct.is_empty() {
                "<inferred>".to_string()
            } else {
                info.goal.direct.join(" + ")
            };
            all.push(HoleListItem {
                key: key.clone(),
                file,
                line,
                expected,
                in_scope_count: info.suggestions.in_scope.len(),
            });
        }
        let total = all.len();
        let cap = if limit == 0 { usize::MAX } else { limit };
        let holes = all.into_iter().skip(offset).take(cap).collect();
        Ok(ListHolesResult { total, holes })
    }

    /// Deep-dive one named typed hole, including matchable bindings in scope.
    pub fn inspect_hole(
        &self,
        hole: &str,
        max_functions: usize,
        package: Option<&str>,
    ) -> Result<InspectHoleResult, String> {
        let analysis = self.analysis(package)?;
        let (key, info) = resolve_hole(&analysis.summary.holes, hole)?;
        let mut suggestions = info.suggestions.clone();
        if max_functions > 0 {
            suggestions.functions.truncate(max_functions);
        }
        let matchable_bindings =
            WorkspaceService::matchable_bindings(&analysis, &key, &info.context);
        let (file, line) = info
            .span
            .as_ref()
            .map(|span| (Some(span.file.clone()), Some(span.line)))
            .unwrap_or((None, None));
        Ok(InspectHoleResult {
            key,
            name: info.name,
            owner: info.owner,
            file,
            line,
            site: info.site,
            context: info.context,
            goal: info.goal,
            suggestions,
            matchable_bindings,
        })
    }

    /// Speculatively substitute one or more named typed holes in a single
    /// compiler pass, optionally writing all modified files atomically when
    /// the fill typechecks.
    pub fn fill_holes(
        &self,
        fills: &[(String, String)],
        apply: bool,
        package: Option<&str>,
    ) -> Result<FillHolesResult, String> {
        if fills.is_empty() {
            return Err("at least one hole fill is required".to_string());
        }
        let ctx = self.context(package)?;
        let overlays = self.overlays();
        let baseline = match query::hole_spans(&ctx, &overlays) {
            Ok(spans) => spans,
            Err(errors) => {
                return Ok(FillHolesResult {
                    typechecks: false,
                    crate_ok: false,
                    applied: false,
                    fills: Vec::new(),
                    errors,
                    new_holes: Vec::new(),
                    remaining_holes_in_touched_files: BTreeMap::new(),
                });
            }
        };
        let baseline_keys: BTreeSet<String> =
            baseline.iter().map(|h| h.key.clone()).collect();

        struct Planned {
            entry: FillHoleEntry,
            canonical: PathBuf,
            start: usize,
            end: usize,
        }
        let mut planned: Vec<Planned> = Vec::new();
        let mut seen_keys: BTreeSet<String> = BTreeSet::new();
        for (hole, expr) in fills {
            let resolved = resolve_baseline_hole(&baseline, hole)?;
            if !seen_keys.insert(resolved.key.clone()) {
                return Err(format!(
                    "duplicate fill target `{}` in the same batch",
                    resolved.key
                ));
            }
            let span: SpanInfo = resolved.span.clone();
            let canonical = self.resolve_overlay_path(Path::new(&span.file));
            let original = overlays
                .get(&canonical)
                .cloned()
                .or_else(|| self.source_text(&span.file))
                .ok_or_else(|| format!("cannot read source file `{}`", span.file))?;
            let start = source::line_col_to_byte(&original, span.line, span.col)
                .ok_or_else(|| format!("cannot resolve hole start {}:{}", span.line, span.col))?;
            let end_line = span.end_line.max(span.line);
            let end = source::line_col_to_byte(&original, end_line, span.end_col)
                .ok_or_else(|| format!("cannot resolve hole end {end_line}:{}", span.end_col))?;
            if start >= end || end > original.len() {
                return Err(format!("hole `{}` has an invalid span", resolved.key));
            }
            for other in &planned {
                if other.canonical == canonical && start < other.end && other.start < end {
                    return Err(format!(
                        "overlapping hole fills `{}` and `{}`",
                        other.entry.hole, resolved.key
                    ));
                }
            }
            planned.push(Planned {
                entry: FillHoleEntry {
                    hole: resolved.key.clone(),
                    replacement: expr.clone(),
                    file: span.file.clone(),
                    span,
                },
                canonical,
                start,
                end,
            });
        }

        let mut updated_files: BTreeMap<PathBuf, String> = BTreeMap::new();
        let mut touched_files: Vec<String> = Vec::new();
        for item in &planned {
            if !touched_files.iter().any(|f| super::same_file(f, &item.entry.file)) {
                touched_files.push(item.entry.file.clone());
            }
            let canonical = item.canonical.clone();
            let base = updated_files
                .get(&canonical)
                .cloned()
                .or_else(|| overlays.get(&canonical).cloned())
                .or_else(|| self.source_text(&item.entry.file))
                .ok_or_else(|| format!("cannot read source file `{}`", item.entry.file))?;
            updated_files.insert(canonical, base);
        }
        let mut per_file: BTreeMap<PathBuf, Vec<&Planned>> = BTreeMap::new();
        for item in &planned {
            per_file.entry(item.canonical.clone()).or_default().push(item);
        }
        for (path, mut items) in per_file {
            items.sort_by_key(|item| item.start);
            let base = updated_files[&path].clone();
            let mut out = String::with_capacity(base.len());
            let mut cursor = 0usize;
            for item in items {
                out.push_str(&base[cursor..item.start]);
                let replacement = source::indent_multiline_replacement(
                    &base,
                    item.start,
                    &item.entry.replacement,
                );
                out.push_str(&replacement);
                cursor = item.end;
            }
            out.push_str(&base[cursor..]);
            updated_files.insert(path, out);
        }

        let mut speculative = overlays.clone();
        for (path, content) in &updated_files {
            speculative.insert(path.clone(), content.clone());
        }
        let checked = query::analyze_fill_crate(&ctx, &speculative)?;
        let mut errors: Vec<DttDiagnostic> = checked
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
            let span = planned.first().map(|p| p.entry.span.clone());
            errors.push(
                DttDiagnostic::error(crate::diag::DiagKind::InferTypeMismatch, message)
                    .with_span(span),
            );
        }
        let typechecks = errors.is_empty();
        let touched_any = |span: &SpanInfo| {
            touched_files
                .iter()
                .any(|file| super::same_file(file, &span.file))
        };
        let remaining: BTreeMap<String, HoleInfoView> = checked
            .holes
            .iter()
            .filter(|(_, info)| info.span.as_ref().is_some_and(&touched_any))
            .map(|(key, info)| (key.clone(), info.clone()))
            .collect();
        let new_holes: Vec<String> = remaining
            .keys()
            .filter(|key| !baseline_keys.contains(*key))
            .cloned()
            .collect();
        let crate_ok = checked.crate_ok;

        let mut applied = false;
        if apply && typechecks {
            let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
            for (path, content) in &updated_files {
                let tmp = path.with_extension(format!(
                    "{}.du-t3-tmp-{}",
                    path.extension()
                        .and_then(|ext| ext.to_str())
                        .unwrap_or("rs"),
                    std::process::id()
                ));
                if let Err(err) = std::fs::write(&tmp, content) {
                    for (_, temp) in &staged {
                        let _ = std::fs::remove_file(temp);
                    }
                    let _ = std::fs::remove_file(&tmp);
                    return Err(format!("cannot stage `{}`: {err}", path.display()));
                }
                staged.push((path.clone(), tmp));
            }
            for (path, tmp) in &staged {
                if let Err(err) = std::fs::rename(tmp, path) {
                    for (_, temp) in &staged {
                        let _ = std::fs::remove_file(temp);
                    }
                    return Err(format!("cannot write `{}`: {err}", path.display()));
                }
            }
            for path in updated_files.keys() {
                self.clear_overlay(path);
            }
            applied = true;
        }

        Ok(FillHolesResult {
            typechecks,
            crate_ok,
            applied,
            fills: planned.into_iter().map(|p| p.entry).collect(),
            errors,
            new_holes,
            remaining_holes_in_touched_files: remaining,
        })
    }
}
