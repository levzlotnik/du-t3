//! `cargo du-t3 analysis --stage <macro|expanded|abi|dtt>` — export structured
//! artifacts for every layer of the `du-t3` compiler pipeline:
//! - `macro`: Macro IR payloads reflected from `Dtt::MacroIrMeta` (`macro.json`)
//! - `expanded`: macro-expanded Rust traits via `-Zunpretty=expanded` (`expanded.rs`)
//! - `abi`: raw trait-level database (`ABI` → `abi.json`)
//! - `dtt`: semantic reconstructed program (`DttIR` → `dtt.json`)

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::abi::ABI;
use crate::service::WorkspaceService;

/// One requested analysis stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Macro,
    Expanded,
    Abi,
    Dtt,
}

/// Parsed CLI options for `cargo du-t3 analysis`.
struct AnalysisArgs {
    stages: Vec<Stage>,
    out_dir: Option<PathBuf>,
    output: Option<PathBuf>,
    pretty: bool,
    item: Option<String>,
    include_deps: bool,
    project_dir: PathBuf,
}

/// Parse a stage token (`macro`, `expanded`, `abi`, or `dtt`).
fn parse_stage(raw: &str) -> Result<Stage, String> {
    match raw {
        "macro" => Ok(Stage::Macro),
        "expanded" => Ok(Stage::Expanded),
        "abi" => Ok(Stage::Abi),
        "dtt" => Ok(Stage::Dtt),
        other => Err(format!(
            "unknown `--stage` value `{other}` (expected `macro`, `expanded`, `abi`, or `dtt`)"
        )),
    }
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

    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].to_string_lossy();
        if let Some(val) = arg.strip_prefix("--stage=") {
            for part in val.split(',').filter(|s| !s.is_empty()) {
                let s = parse_stage(part)?;
                if !stages.contains(&s) {
                    stages.push(s);
                }
            }
        } else if arg == "--stage" {
            i += 1;
            let val = rest
                .get(i)
                .ok_or_else(|| "`--stage` expects `macro`, `expanded`, `abi`, or `dtt`".to_string())?;
            for part in val.to_string_lossy().split(',').filter(|s| !s.is_empty()) {
                let s = parse_stage(part)?;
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
        } else {
            return Err(format!("unknown `analysis` argument `{arg}`"));
        }
        i += 1;
    }

    if stages.is_empty() {
        stages.push(Stage::Dtt);
    }
    if out_dir.is_some() && output.is_some() {
        return Err("cannot pass both `--out-dir` and `--output`".to_string());
    }
    let pretty = pretty || out_dir.is_some() || output.is_some();
    Ok(AnalysisArgs {
        stages,
        out_dir,
        output,
        pretty,
        item,
        include_deps,
        project_dir,
    })
}

/// Serialize a value to compact or pretty JSON.
fn to_json<T: serde::Serialize>(val: &T, pretty: bool) -> Result<String, String> {
    let res = if pretty {
        serde_json::to_string_pretty(val)
    } else {
        serde_json::to_string(val)
    };
    res.map_err(|e| format!("failed to serialize JSON: {e}"))
}

/// Clean up `rustc -Zunpretty=expanded`'s aggressive 78-column wrapping by
/// joining continuation lines (e.g. `type\n    At<...>`, `#[doc =\n    "..."]`,
/// `Out\n    : IsDefEq`, `as\n    self::...`) while keeping block indentation.
fn tidy_expanded_rs(raw: &str) -> String {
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
fn emit_expanded(svc: &WorkspaceService) -> Result<String, String> {
    let raw_args = svc.rustc_args_for_root()?;
    let rustc = crate::built_rustc().unwrap_or_else(|| PathBuf::from("rustc"));
    let mut cmd = std::process::Command::new(rustc);
    cmd.env("RUSTC_BOOTSTRAP", "1");
    cmd.arg("-Zunpretty=expanded");
    let mut skip_next = false;
    for arg in raw_args {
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

    let want_macro = args.stages.contains(&Stage::Macro);
    let want_expanded = args.stages.contains(&Stage::Expanded);
    let want_abi = args.stages.contains(&Stage::Abi);
    let want_dtt = args.stages.contains(&Stage::Dtt);
    let item_filter = args.item.clone();
    let include_deps = args.include_deps;
    let pretty = args.pretty;

    let expanded_rs = if want_expanded {
        match emit_expanded(&svc) {
            Ok(rs) => Some(rs),
            Err(msg) => {
                eprintln!("[dtt] {msg}");
                return ExitCode::from(1);
            }
        }
    } else {
        None
    };

    let (macro_snap, abi_snap, dtt_snap) = if want_macro || want_abi || want_dtt {
        let extra_rustc_args: Vec<String> = Vec::new();
        let result = svc.run_with_program_args(want_macro, &extra_rustc_args, move |tcx, prog| {
            let abi = ABI::from_program(tcx, prog);
            let macro_json = if want_macro {
                Some(abi.macro_ir_snapshot(include_deps))
            } else {
                None
            };
            let abi_json = if want_abi {
                Some(abi.snapshot(include_deps))
            } else {
                None
            };
            let dtt_json = if want_dtt {
                let ir = abi.reconstruct_ir();
                Some(ir.snapshot(item_filter.as_deref(), include_deps))
            } else {
                None
            };
            (macro_json, abi_json, dtt_json)
        });
        match result {
            Ok(tuple) => tuple,
            Err(msg) => {
                eprintln!("[dtt] {msg}");
                return ExitCode::from(1);
            }
        }
    } else {
        (None, None, None)
    };

    if let Some(dir) = &args.out_dir {
        if let Err(e) = fs::create_dir_all(dir) {
            eprintln!("[dtt] cannot create `{}`: {e}", dir.display());
            return ExitCode::from(1);
        }
        let writes: [(&str, Result<Option<String>, String>); 4] = [
            ("macro.json", macro_snap.as_ref().map(|s| to_json(s, pretty)).transpose()),
            ("expanded.rs", Ok(expanded_rs)),
            ("abi.json", abi_snap.as_ref().map(|s| to_json(s, pretty)).transpose()),
            ("dtt.json", dtt_snap.as_ref().map(|s| to_json(s, pretty)).transpose()),
        ];
        for (fname, content) in writes {
            match content {
                Ok(Some(text)) => {
                    let path = dir.join(fname);
                    let body = if text.ends_with('\n') {
                        text
                    } else {
                        format!("{text}\n")
                    };
                    if let Err(e) = fs::write(&path, body) {
                        eprintln!("[dtt] cannot write `{}`: {e}", path.display());
                        return ExitCode::from(1);
                    }
                }
                Ok(None) => {}
                Err(msg) => {
                    eprintln!("[dtt] {msg}");
                    return ExitCode::from(1);
                }
            }
        }
        return ExitCode::SUCCESS;
    }

    let rendered = if args.stages.len() == 1 {
        match args.stages[0] {
            Stage::Macro => macro_snap.as_ref().map(|s| to_json(s, pretty)),
            Stage::Expanded => expanded_rs.map(Ok),
            Stage::Abi => abi_snap.as_ref().map(|s| to_json(s, pretty)),
            Stage::Dtt => dtt_snap.as_ref().map(|s| to_json(s, pretty)),
        }
        .unwrap_or_else(|| Err("missing stage output".to_string()))
    } else {
        let mut map = serde_json::Map::new();
        if let Some(s) = &macro_snap {
            map.insert("macro".to_string(), serde_json::to_value(s).unwrap_or_default());
        }
        if let Some(rs) = &expanded_rs {
            map.insert("expanded".to_string(), serde_json::Value::String(rs.clone()));
        }
        if let Some(s) = &abi_snap {
            map.insert("abi".to_string(), serde_json::to_value(s).unwrap_or_default());
        }
        if let Some(s) = &dtt_snap {
            map.insert("dtt".to_string(), serde_json::to_value(s).unwrap_or_default());
        }
        to_json(&serde_json::Value::Object(map), pretty)
    };

    let text = match rendered {
        Ok(t) => t,
        Err(msg) => {
            eprintln!("[dtt] {msg}");
            return ExitCode::from(1);
        }
    };

    if let Some(path) = &args.output {
        if let Err(e) = fs::write(path, format!("{text}\n")) {
            eprintln!("[dtt] cannot write `{}`: {e}", path.display());
            return ExitCode::from(1);
        }
    } else {
        println!("{text}");
    }
    ExitCode::SUCCESS
}
