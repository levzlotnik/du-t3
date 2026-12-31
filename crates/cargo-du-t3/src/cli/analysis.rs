//! `cargo du-t3 analysis --stage <macro|expanded|abi|dtt>` — export structured
//! artifacts for every layer of the `du-t3` compiler pipeline:
//! - `macro`: Macro IR payloads reflected from `Dtt::MacroIrMeta` (`macro.json`)
//! - `expanded`: macro-expanded Rust traits via `-Zunpretty=expanded` (`expanded.rs`)
//! - `abi`: raw trait-level database (`ABI` → `abi.json`)
//! - `dtt`: semantic reconstructed program (`DttIR` → `dtt.json`)
//!
//! Accepts an optional inline `du_t3::program!` snippet via `--code <snippet>`,
//! `--code-file <path>`, or `--stdin`.

use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::service::{AnalysisStage, WorkspaceService};

/// Parsed CLI options for `cargo du-t3 analysis`.
struct AnalysisArgs {
    stages: Vec<AnalysisStage>,
    out_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    pretty: bool,
    item: Option<String>,
    include_deps: bool,
    project_dir: PathBuf,
    package: Option<String>,
    code: Option<String>,
}

/// Parse arguments for `cargo du-t3 analysis`.
fn parse_args(rest: &[OsString]) -> Result<AnalysisArgs, String> {
    let mut stages = Vec::new();
    let mut out_dir = None;
    let mut output = None;
    let mut pretty = false;
    let mut item = None;
    let mut include_deps = false;
    let mut project_dir = PathBuf::from(".");
    let mut package = None;
    let mut code = None;
    let mut code_file = None;
    let mut use_stdin = false;

    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].to_string_lossy();
        if let Some(val) = arg.strip_prefix("--stage=") {
            for part in val.split(',').filter(|s| !s.is_empty()) {
                let s = AnalysisStage::parse(part)?;
                if !stages.contains(&s) {
                    stages.push(s);
                }
            }
        } else if arg == "--stage" {
            i += 1;
            let val = rest.get(i).ok_or_else(|| {
                "`--stage` expects `macro`, `expanded`, `abi`, or `dtt`".to_string()
            })?;
            for part in val.to_string_lossy().split(',').filter(|s| !s.is_empty()) {
                let s = AnalysisStage::parse(part)?;
                if !stages.contains(&s) {
                    stages.push(s);
                }
            }
        } else if let Some(val) = arg.strip_prefix("--out-dir=") {
            out_dir = Some(PathBuf::from(val));
        } else if arg == "--out-dir" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--out-dir` needs a directory".to_string())?;
            out_dir = Some(PathBuf::from(val));
        } else if let Some(val) = arg.strip_prefix("--output=") {
            output = Some(PathBuf::from(val));
        } else if arg == "-o" || arg == "--output" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--output` needs a file path".to_string())?;
            output = Some(PathBuf::from(val));
        } else if arg == "--pretty" {
            pretty = true;
        } else if let Some(val) = arg.strip_prefix("--item=") {
            item = Some(val.to_string());
        } else if arg == "--item" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--item` needs a path".to_string())?;
            item = Some(val.to_string_lossy().into_owned());
        } else if arg == "--include-deps" {
            include_deps = true;
        } else if let Some(val) = arg.strip_prefix("--project-dir=") {
            project_dir = PathBuf::from(val);
        } else if arg == "--project-dir" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--project-dir` needs a directory".to_string())?;
            project_dir = PathBuf::from(val);
        } else if let Some(val) = arg.strip_prefix("--package=") {
            package = Some(val.to_string());
        } else if arg == "-p" || arg == "--package" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--package` needs a package name".to_string())?;
            package = Some(val.to_string_lossy().into_owned());
        } else if let Some(val) = arg.strip_prefix("--code=") {
            code = Some(val.to_string());
        } else if arg == "--code" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--code` needs an inline snippet".to_string())?;
            code = Some(val.to_string_lossy().into_owned());
        } else if let Some(val) = arg.strip_prefix("--code-file=") {
            code_file = Some(PathBuf::from(val));
        } else if arg == "--code-file" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--code-file` needs a file path".to_string())?;
            code_file = Some(PathBuf::from(val));
        } else if arg == "--stdin" {
            use_stdin = true;
        } else {
            return Err(format!("unknown `analysis` argument `{arg}`"));
        }
        i += 1;
    }

    if stages.is_empty() {
        stages.push(AnalysisStage::Dtt);
    }
    if out_dir.is_some() && output.is_some() {
        return Err("cannot pass both `--out-dir` and `--output`".to_string());
    }
    let code_sources = usize::from(code.is_some())
        + usize::from(code_file.is_some())
        + usize::from(use_stdin);
    if code_sources > 1 {
        return Err("pass at most one of `--code`, `--code-file`, or `--stdin`".to_string());
    }
    let code = if let Some(path) = code_file {
        let content = fs::read_to_string(&path)
            .map_err(|e| format!("cannot read `--code-file` `{}`: {e}", path.display()))?;
        Some(content)
    } else if use_stdin {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| format!("cannot read `--stdin`: {e}"))?;
        Some(buf)
    } else {
        code
    };
    let pretty = pretty || out_dir.is_some() || output.is_some();
    Ok(AnalysisArgs {
        stages,
        out_dir,
        output,
        pretty,
        item,
        include_deps,
        project_dir,
        package,
        code,
    })
}

/// Run `cargo du-t3 analysis`.
pub(crate) fn run_analysis(rest: &[OsString]) -> ExitCode {
    let args = match parse_args(rest) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("[dtt] {msg}");
            return ExitCode::from(2);
        }
    };
    let svc = WorkspaceService::new(args.project_dir);

    if let Some(dir) = &args.out_dir {
        if let Err(msg) = svc.run_analysis(
            &args.stages,
            dir,
            args.item.as_deref(),
            args.include_deps,
            args.pretty,
            args.code.as_deref(),
            args.package.as_deref(),
        ) {
            eprintln!("[dtt] {msg}");
            return ExitCode::from(1);
        }
        return ExitCode::SUCCESS;
    }

    if args.stages.len() != 1 {
        eprintln!(
            "[dtt] multiple `--stage` flags require `--out-dir <dir>` (got {} stages)",
            args.stages.len()
        );
        return ExitCode::from(2);
    }

    let tmp_dir = std::env::temp_dir().join(format!("du_t3_analysis_cli_{}", std::process::id()));
    let res = svc.run_analysis(
        &args.stages,
        &tmp_dir,
        args.item.as_deref(),
        args.include_deps,
        args.pretty,
        args.code.as_deref(),
        args.package.as_deref(),
    );
    let body = match res {
        Ok(manifest) => match manifest.files.first() {
            Some(entry) => fs::read_to_string(&entry.path)
                .map_err(|e| format!("cannot read `{}`: {e}", entry.path)),
            None => Err("no output produced".to_string()),
        },
        Err(msg) => Err(msg),
    };
    let _ = fs::remove_dir_all(&tmp_dir);

    let text = match body {
        Ok(t) => t,
        Err(msg) => {
            eprintln!("[dtt] {msg}");
            return ExitCode::from(1);
        }
    };
    if let Some(out_path) = &args.output {
        if let Some(parent) = out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("[dtt] cannot create `{}`: {e}", parent.display());
                return ExitCode::from(1);
            }
        }
        if let Err(e) = fs::write(out_path, &text) {
            eprintln!("[dtt] cannot write `{}`: {e}", out_path.display());
            return ExitCode::from(1);
        }
    } else {
        print!("{text}");
    }
    ExitCode::SUCCESS
}
