//! Shared multi-stage compiler analysis pipeline (`macro`, `expanded`, `abi`, `dtt`)
//! backing both `cargo du-t3 analysis` and the `analysis` MCP tool.
//!
//! Writes requested stage artifacts (`macro.json`, `expanded.rs`, `abi.json`,
//! `dtt.json`) into an output directory and returns a compact file manifest
//! (`path`, `bytes`, `lines`) so MCP responses stay tiny while agents read or
//! grep the full artifacts directly on disk.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::abi::ABI;

use super::WorkspaceService;

/// Monotonic counter keeping temporary inline source files unique within a process.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// One requested analysis stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalysisStage {
    /// Lossless Macro IR JSON reflected from `Dtt::MacroIrMeta`.
    Macro,
    /// Macro-expanded Rust source from `rustc -Zunpretty=expanded`.
    Expanded,
    /// Raw trait-level `ABI` database JSON.
    Abi,
    /// Reconstructed semantic `DttIR` JSON.
    Dtt,
}

impl AnalysisStage {
    /// Parse a stage name (`macro`, `expanded`, `abi`, or `dtt`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim() {
            "macro" => Ok(AnalysisStage::Macro),
            "expanded" => Ok(AnalysisStage::Expanded),
            "abi" => Ok(AnalysisStage::Abi),
            "dtt" => Ok(AnalysisStage::Dtt),
            other => Err(format!(
                "unknown stage `{other}` (expected `macro`, `expanded`, `abi`, or `dtt`)"
            )),
        }
    }

    /// Lowercase stage identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            AnalysisStage::Macro => "macro",
            AnalysisStage::Expanded => "expanded",
            AnalysisStage::Abi => "abi",
            AnalysisStage::Dtt => "dtt",
        }
    }

    /// Canonical output filename inside `out_dir`.
    pub fn filename(self) -> &'static str {
        match self {
            AnalysisStage::Macro => "macro.json",
            AnalysisStage::Expanded => "expanded.rs",
            AnalysisStage::Abi => "abi.json",
            AnalysisStage::Dtt => "dtt.json",
        }
    }
}

/// One written stage artifact entry returned in [`AnalysisResult`].
#[derive(Clone, Debug, Serialize)]
pub struct AnalysisFileEntry {
    /// Stage identifier (`macro`, `expanded`, `abi`, or `dtt`).
    pub stage: &'static str,
    /// Full path of the written file.
    pub path: String,
    /// File size in bytes.
    pub bytes: usize,
    /// Number of lines in the file.
    pub lines: usize,
}

/// Compact manifest returned by [`WorkspaceService::run_analysis`].
#[derive(Clone, Debug, Serialize)]
pub struct AnalysisResult {
    /// Output directory containing the written stage files.
    pub out_dir: String,
    /// Whether an inline `du_t3::program!` snippet was analyzed.
    pub inline: bool,
    /// Written stage artifacts in canonical order.
    pub files: Vec<AnalysisFileEntry>,
}

/// Guard removing a temporary inline `.rs` file on drop.
struct TempSourceFile {
    path: PathBuf,
}

impl TempSourceFile {
    fn create(code: &str) -> Result<Self, String> {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "du_t3_analysis_inline_{}_{id}.rs",
            std::process::id()
        ));
        let source = wrap_inline_source(code);
        fs::write(&path, source)
            .map_err(|e| format!("cannot write inline source `{}`: {e}", path.display()))?;
        Ok(Self { path })
    }
}

impl Drop for TempSourceFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// Wrap an inline snippet into a compilable crate root.
///
/// If the snippet already invokes `program!`, it is kept verbatim (prepending
/// `du_t3::setup!();` when missing). Otherwise it is wrapped inside
/// `du_t3::setup!(); du_t3::program! { ... }`.
fn wrap_inline_source(code: &str) -> String {
    let trimmed = code.trim();
    let has_setup = trimmed.contains("setup!");
    let has_program = trimmed.contains("program!");
    if has_program {
        if has_setup {
            format!("{trimmed}\n")
        } else {
            format!("du_t3::setup!();\n\n{trimmed}\n")
        }
    } else if has_setup {
        format!("{trimmed}\n")
    } else {
        format!("du_t3::setup!();\n\ndu_t3::program! {{\n{trimmed}\n}}\n")
    }
}

/// Rewrite a package's resolved `rustc_args` to compile `inline_src` as a
/// scratch library crate reusing every `--extern` dependency flag.
fn rewrite_args_for_inline(base_args: &[String], root_src: &Path, inline_src: &Path) -> Vec<String> {
    let root_canon = fs::canonicalize(root_src).ok();
    let mut out = Vec::with_capacity(base_args.len() + 2);
    let mut replaced_src = false;
    let mut has_crate_type = false;
    let mut i = 0;
    while i < base_args.len() {
        let arg = &base_args[i];
        if arg == "--crate-name" && i + 1 < base_args.len() {
            out.push(arg.clone());
            out.push("du_t3_inline_analysis".to_string());
            i += 2;
            continue;
        }
        if arg.starts_with("--crate-name=") {
            out.push("--crate-name=du_t3_inline_analysis".to_string());
            i += 1;
            continue;
        }
        if arg == "--crate-type" || arg.starts_with("--crate-type=") {
            has_crate_type = true;
            if arg == "--crate-type" && i + 1 < base_args.len() {
                out.push(arg.clone());
                out.push("lib".to_string());
                i += 2;
                continue;
            }
            out.push("--crate-type=lib".to_string());
            i += 1;
            continue;
        }
        if arg == "--test" {
            i += 1;
            continue;
        }
        if !replaced_src && !arg.starts_with('-') {
            let p = Path::new(arg);
            let is_root = p == root_src
                || root_canon
                    .as_ref()
                    .zip(fs::canonicalize(p).ok().as_ref())
                    .is_some_and(|(a, b)| a == b)
                || arg.ends_with(".rs");
            if is_root {
                out.push(inline_src.display().to_string());
                replaced_src = true;
                i += 1;
                continue;
            }
        }
        out.push(arg.clone());
        i += 1;
    }
    if !replaced_src {
        out.push(inline_src.display().to_string());
    }
    if !has_crate_type {
        out.push("--crate-type=lib".to_string());
    }
    out
}

/// Clean up `rustc -Zunpretty=expanded`'s aggressive 78-column wrapping by
/// joining continuation lines (e.g. `type\n    At<...>`, `#[doc =\n    "..."]`,
/// `Out\n    : IsDefEq`, `as\n    self::...`) while keeping block indentation.
pub(crate) fn tidy_expanded_rs(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < lines.len() {
        let mut cur = lines[i].to_string();
        i += 1;
        while i < lines.len() {
            let trimmed_cur = cur.trim_end();
            let next_trim = lines[i].trim();
            if trimmed_cur.is_empty() || next_trim.is_empty() {
                break;
            }
            let join_after = trimmed_cur.ends_with('=')
                || trimmed_cur.ends_with("as")
                || trimmed_cur.ends_with("where")
                || trimmed_cur.ends_with("type")
                || trimmed_cur.ends_with("const")
                || trimmed_cur.ends_with("fn")
                || trimmed_cur.ends_with("for")
                || trimmed_cur.ends_with('+')
                || trimmed_cur.ends_with("->");
            let join_before = next_trim.starts_with(':')
                || next_trim.starts_with("where ")
                || next_trim.starts_with('>');
            if join_after || join_before {
                let no_space = next_trim.starts_with(':') && !next_trim.starts_with("::");
                cur = if no_space {
                    format!("{trimmed_cur}{next_trim}")
                } else {
                    format!("{trimmed_cur} {next_trim}")
                };
                i += 1;
            } else {
                break;
            }
        }
        out.push_str(&cur);
        out.push('\n');
    }
    out
}

/// Run `rustc -Zunpretty=expanded` using the pinned built toolchain.
fn emit_expanded_for_args(rustc_args: &[String]) -> Result<String, String> {
    let rustc = crate::built_rustc().unwrap_or_else(|| PathBuf::from("rustc"));
    let mut cmd = std::process::Command::new(rustc);
    cmd.env("RUSTC_BOOTSTRAP", "1");
    cmd.arg("-Zunpretty=expanded");
    let mut skip_next = false;
    for arg in rustc_args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg == "-o" || arg == "--out-dir" {
            skip_next = true;
            continue;
        }
        if arg.starts_with("--emit=") || arg.starts_with("--out-dir=") {
            continue;
        }
        cmd.arg(arg);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed to run `rustc -Zunpretty=expanded`: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("`rustc -Zunpretty=expanded` failed:\n{stderr}"));
    }
    let raw = String::from_utf8(out.stdout)
        .map_err(|e| format!("expanded Rust output was not valid UTF-8: {e}"))?;
    Ok(tidy_expanded_rs(&raw))
}

/// Serialize a value to compact or pretty JSON.
fn to_json<T: Serialize>(val: &T, pretty: bool) -> Result<String, String> {
    let res = if pretty {
        serde_json::to_string_pretty(val)
    } else {
        serde_json::to_string(val)
    };
    res.map_err(|e| format!("failed to serialize JSON: {e}"))
}

/// Write one stage artifact into `out_dir` and return its manifest entry.
fn write_stage_file(
    out_dir: &Path,
    stage: AnalysisStage,
    text: String,
) -> Result<AnalysisFileEntry, String> {
    let path = out_dir.join(stage.filename());
    let body = if text.ends_with('\n') {
        text
    } else {
        format!("{text}\n")
    };
    let bytes = body.len();
    let lines = body.lines().count();
    fs::write(&path, body)
        .map_err(|e| format!("cannot write `{}`: {e}", path.display()))?;
    Ok(AnalysisFileEntry {
        stage: stage.as_str(),
        path: path.display().to_string(),
        bytes,
        lines,
    })
}

impl WorkspaceService {
    /// Run the requested analysis stages for either the workspace crate or an
    /// optional inline `du_t3::program!` snippet, writing artifacts to `out_dir`
    /// and returning only the compact file manifest.
    #[allow(clippy::too_many_arguments)]
    pub fn run_analysis(
        &self,
        stages: &[AnalysisStage],
        out_dir: &Path,
        item_filter: Option<&str>,
        include_deps: bool,
        pretty: bool,
        code: Option<&str>,
        package: Option<&str>,
    ) -> Result<AnalysisResult, String> {
        let stages = if stages.is_empty() {
            vec![AnalysisStage::Dtt]
        } else {
            stages.to_vec()
        };
        let want_macro = stages.contains(&AnalysisStage::Macro);
        let want_expanded = stages.contains(&AnalysisStage::Expanded);
        let want_abi = stages.contains(&AnalysisStage::Abi);
        let want_dtt = stages.contains(&AnalysisStage::Dtt);

        let ctx = self.context(package)?;
        let temp_src = match code {
            Some(snippet) => Some(TempSourceFile::create(snippet)?),
            None => None,
        };
        let rustc_args = match &temp_src {
            Some(tmp) => rewrite_args_for_inline(&ctx.rustc_args, &ctx.root_src, &tmp.path),
            None => ctx.rustc_args.clone(),
        };

        let expanded_rs = if want_expanded {
            Some(emit_expanded_for_args(&rustc_args)?)
        } else {
            None
        };

        let item_owned = item_filter.map(str::to_owned);
        let (macro_snap, abi_snap, dtt_snap) = if want_macro || want_abi || want_dtt {
            self.run_with_rustc_args(want_macro, &rustc_args, move |tcx, prog| {
                let abi = ABI::from_program(tcx, prog);
                let macro_json = want_macro.then(|| abi.macro_ir_snapshot(include_deps));
                let abi_json = want_abi.then(|| abi.snapshot(include_deps));
                let dtt_json = want_dtt.then(|| {
                    let ir = abi.reconstruct_ir();
                    ir.snapshot(item_owned.as_deref(), include_deps)
                });
                (macro_json, abi_json, dtt_json)
            })?
        } else {
            (None, None, None)
        };

        fs::create_dir_all(out_dir)
            .map_err(|e| format!("cannot create `{}`: {e}", out_dir.display()))?;

        let mut files = Vec::new();
        if let Some(s) = macro_snap {
            files.push(write_stage_file(out_dir, AnalysisStage::Macro, to_json(&s, pretty)?)?);
        }
        if let Some(rs) = expanded_rs {
            files.push(write_stage_file(out_dir, AnalysisStage::Expanded, rs)?);
        }
        if let Some(s) = abi_snap {
            files.push(write_stage_file(out_dir, AnalysisStage::Abi, to_json(&s, pretty)?)?);
        }
        if let Some(s) = dtt_snap {
            files.push(write_stage_file(out_dir, AnalysisStage::Dtt, to_json(&s, pretty)?)?);
        }

        let canonical_out = fs::canonicalize(out_dir).unwrap_or_else(|_| out_dir.to_path_buf());
        Ok(AnalysisResult {
            out_dir: canonical_out.display().to_string(),
            inline: temp_src.is_some(),
            files,
        })
    }
}
