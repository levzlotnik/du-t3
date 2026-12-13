//! Path matching and cursor-to-span lookup helpers for [`super::WorkspaceService`].

use std::path::{Component, Path, PathBuf};

use crate::diag::DttDiagnostic;

use super::query::GoalEntry;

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
