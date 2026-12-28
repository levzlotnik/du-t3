//! Source-text helpers for `show_definition` (extracting original surface item
//! snippets with doc comments and balanced delimiters) and `fill_holes`
//! (converting 1-based `SpanInfo` coordinates to byte offsets for exact
//! in-memory or on-disk splicing).

use crate::diag::SpanInfo;

/// Convert a 1-based `(line, char_col)` pair into a byte offset inside `source`.
pub(crate) fn line_col_to_byte(source: &str, line_1: usize, col_1: usize) -> Option<usize> {
    if line_1 == 0 || col_1 == 0 {
        return None;
    }
    let target_line = line_1 - 1;
    let target_col = col_1 - 1;

    let mut cur_line = 0usize;
    let mut line_start = 0usize;
    for chunk in source.split_inclusive('\n') {
        if cur_line == target_line {
            let line_body = chunk.strip_suffix('\n').unwrap_or(chunk);
            let line_body = line_body.strip_suffix('\r').unwrap_or(line_body);
            let mut byte_in_line = 0usize;
            for (chars_seen, (idx, ch)) in line_body.char_indices().enumerate() {
                if chars_seen == target_col {
                    return Some(line_start + idx);
                }
                byte_in_line = idx + ch.len_utf8();
            }
            if line_body.chars().count() == target_col {
                return Some(line_start + byte_in_line);
            }
            return None;
        }
        line_start += chunk.len();
        cur_line += 1;
    }

    if cur_line == target_line && target_col == 0 {
        return Some(source.len());
    }
    None
}

/// Indent every line after the first in a multiline replacement to match the
/// leading whitespace of the source line containing byte offset `offset`.
pub(crate) fn indent_multiline_replacement(
    source: &str,
    offset: usize,
    replacement: &str,
) -> String {
    if !replacement.contains('\n') {
        return replacement.to_string();
    }
    let line_start = source[..offset]
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    let indent: String = source[line_start..offset]
        .chars()
        .take_while(|ch| *ch == ' ' || *ch == '\t')
        .collect();
    if indent.is_empty() {
        return replacement.to_string();
    }
    let mut out = String::with_capacity(replacement.len() + indent.len() * 4);
    for (index, line) in replacement.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
            if !line.is_empty() {
                out.push_str(&indent);
            }
        }
        out.push_str(line);
    }
    out
}

/// Replace `span` inside `source` with `replacement`.
#[cfg(test)]
pub(crate) fn splice_span(
    source: &str,
    span: &SpanInfo,
    replacement: &str,
) -> Result<String, String> {
    let end_line = span.end_line.max(span.line);
    let start = line_col_to_byte(source, span.line, span.col).ok_or_else(|| {
        format!(
            "cannot resolve start position {}:{} in `{}`",
            span.line, span.col, span.file
        )
    })?;
    let end = line_col_to_byte(source, end_line, span.end_col).ok_or_else(|| {
        format!(
            "cannot resolve end position {}:{} in `{}`",
            end_line, span.end_col, span.file
        )
    })?;
    if start > end || end > source.len() {
        return Err(format!(
            "invalid byte range {start}..{end} in `{}`",
            span.file
        ));
    }
    let mut out = String::with_capacity(source.len() - (end - start) + replacement.len());
    out.push_str(&source[..start]);
    out.push_str(replacement);
    out.push_str(&source[end..]);
    Ok(out)
}

/// Opening keyword(s) for a surface item kind.
fn kind_keywords(kind: &str) -> &'static [&'static str] {
    match kind {
        "zenum" => &["zenum"],
        "zstruct" => &["zstruct"],
        "decl_zfn" => &["decl"],
        "zfn" => &["zfn"],
        _ => &[],
    }
}

/// Whether `line` contains `kw` as a standalone word (outside leading `//`).
fn line_has_keyword(line: &str, kw: &str) -> bool {
    let code = line.split("//").next().unwrap_or(line);
    for (idx, _) in code.match_indices(kw) {
        let before_ok = idx == 0
            || !code[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        let after = idx + kw.len();
        let after_ok = after == code.len()
            || !code[after..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_');
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

/// Extract the full surface definition snippet for an item whose identifier
/// sits at `span`, including contiguous leading `///` doc comments and `#[...]`
/// attributes through its balanced closing `}` (or `;` for `decl zfn`).
pub(crate) fn extract_definition_snippet(
    source: &str,
    span: &SpanInfo,
    kind: &str,
) -> (SpanInfo, String) {
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() || span.line == 0 || span.line > lines.len() {
        return (span.clone(), String::new());
    }

    if kind == "hole" {
        let start_idx = span.line.saturating_sub(1);
        let end_idx = span.end_line.max(span.line).saturating_sub(1).min(lines.len() - 1);
        let snippet = lines[start_idx..=end_idx].join("\n");
        return (span.clone(), snippet);
    }

    let keywords = kind_keywords(kind);
    let mut header_idx = span.line - 1;
    for back in 0..=4usize {
        if let Some(candidate) = (span.line - 1).checked_sub(back) {
            if keywords.iter().any(|kw| line_has_keyword(lines[candidate], kw)) {
                header_idx = candidate;
                break;
            }
        }
    }

    let mut start_idx = header_idx;
    while start_idx > 0 {
        let prev = lines[start_idx - 1].trim();
        if prev.starts_with("///") || prev.starts_with("#[") {
            start_idx -= 1;
        } else {
            break;
        }
    }

    let end_idx = scan_balanced_end(&lines, header_idx, kind == "decl_zfn");
    let snippet = lines[start_idx..=end_idx].join("\n");
    let end_col = lines[end_idx].chars().count() + 1;
    let out_span = SpanInfo {
        file: span.file.clone(),
        line: start_idx + 1,
        col: 1,
        end_line: end_idx + 1,
        end_col,
    };
    (out_span, snippet)
}

/// Scan forward from `header_idx` across balanced `{ ... }` (ignoring comments
/// and string/char literals) to locate the closing line index of an item.
fn scan_balanced_end(lines: &[&str], header_idx: usize, stop_at_semi: bool) -> usize {
    let mut brace_depth = 0usize;
    let mut seen_brace = false;
    let mut block_comment = 0usize;

    for (line_idx, line) in lines.iter().enumerate().skip(header_idx) {
        let bytes = line.as_bytes();
        let mut i = 0usize;
        let mut in_string = false;
        let mut in_char = false;

        while i < bytes.len() {
            let b = bytes[i];
            let next = bytes.get(i + 1).copied();

            if block_comment > 0 {
                if b == b'/' && next == Some(b'*') {
                    block_comment += 1;
                    i += 2;
                    continue;
                }
                if b == b'*' && next == Some(b'/') {
                    block_comment -= 1;
                    i += 2;
                    continue;
                }
                i += 1;
                continue;
            }

            if in_string {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_string = false;
                }
                i += 1;
                continue;
            }

            if in_char {
                if b == b'\\' {
                    i += 2;
                    continue;
                }
                if b == b'\'' {
                    in_char = false;
                }
                i += 1;
                continue;
            }

            if b == b'/' && next == Some(b'/') {
                break;
            }
            if b == b'/' && next == Some(b'*') {
                block_comment += 1;
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = true;
                i += 1;
                continue;
            }
            if b == b'\'' {
                let is_char_lit = bytes
                    .get(i + 1)
                    .is_some_and(|&c| c == b'\\' || bytes.get(i + 2) == Some(&b'\''));
                if is_char_lit {
                    in_char = true;
                    i += 1;
                    continue;
                }
            }

            if b == b'{' {
                brace_depth += 1;
                seen_brace = true;
            } else if b == b'}' && brace_depth > 0 {
                brace_depth -= 1;
                if seen_brace && brace_depth == 0 {
                    return line_idx;
                }
            } else if stop_at_semi && b == b';' && brace_depth == 0 {
                return line_idx;
            }

            i += 1;
        }
    }

    header_idx
}

/// Collect the `use` imports declared inside the enclosing `du_t3::program!`
/// block that contains `span`.
pub(crate) fn enclosing_program_imports(source: &str, span: &SpanInfo) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() || span.line == 0 {
        return Vec::new();
    }
    let target = span.line - 1;
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut idx = 0usize;
    while idx < lines.len() {
        if lines[idx].contains("program!")
            && lines[idx][lines[idx].find("program!").unwrap_or(0)..].contains('{')
        {
            let end = scan_balanced_end(&lines, idx, false);
            if end < idx {
                idx += 1;
            } else {
                ranges.push((idx, end));
                idx = end + 1;
            }
        } else {
            idx += 1;
        }
    }
    let Some((start, end)) = ranges
        .into_iter()
        .find(|(start, end)| *start <= target && target <= *end)
    else {
        return Vec::new();
    };
    let mut imports = Vec::new();
    let mut i = start;
    while i <= end {
        let trimmed = lines[i].trim();
        if trimmed.starts_with("use ")
            || trimmed.starts_with("pub use ")
            || trimmed.starts_with("extern ")
        {
            let mut statement = trimmed.to_string();
            while !statement.ends_with(';') && i < end {
                i += 1;
                statement.push(' ');
                statement.push_str(lines[i].trim());
            }
            if statement.ends_with(';') {
                imports.push(statement);
            }
        }
        i += 1;
    }
    imports
}

#[cfg(test)]
mod tests {
    use super::{extract_definition_snippet, splice_span};
    use crate::diag::SpanInfo;

    #[test]
    fn extracts_doc_comments_and_balanced_body() {
        let src = "\
du_t3::program! {
    /// A sample enum.
    zenum Mode {
        Fast,
        Safe,
    }

    /// Function with braces in string.
    zfn Label<M: Mode::Value>: Mode::Value {
        match M {
            Mode::Fast => Mode::Fast,
            Mode::Safe => Mode::Safe,
        }
    }
}
";
        let span = SpanInfo {
            file: "lib.rs".into(),
            line: 3,
            col: 11,
            end_line: 3,
            end_col: 15,
        };
        let (out_span, snippet) = extract_definition_snippet(src, &span, "zenum");
        assert_eq!(out_span.line, 2);
        assert_eq!(out_span.end_line, 6);
        assert!(snippet.contains("/// A sample enum."));
        assert!(snippet.contains("Safe,"));
    }

    #[test]
    fn splices_exact_hole_span() {
        let src = "zfn Todo<N: TNat::Value>: TNat::Value {\n    TNat::Succ<?inner>\n}\n";
        let span = SpanInfo {
            file: "lib.rs".into(),
            line: 2,
            col: 16,
            end_line: 2,
            end_col: 22,
        };
        let spliced = splice_span(src, &span, "N").expect("splice");
        assert_eq!(
            spliced,
            "zfn Todo<N: TNat::Value>: TNat::Value {\n    TNat::Succ<N>\n}\n"
        );
    }
}
