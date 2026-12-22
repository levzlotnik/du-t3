//! Shared flag parsing and output helpers for direct CLI query subcommands.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Serialize;

/// Shared query options parsed across CLI query subcommands.
pub(super) struct QueryArgs {
    /// Project root passed via `--project-dir`.
    pub project_dir: PathBuf,
    /// Optional `--package` / `-p` selector.
    pub package: Option<String>,
    /// Whether `--json` was requested.
    pub json: bool,
    /// Whether `--apply` was requested for `fill-holes`.
    pub apply: bool,
    /// Extra `use` items passed via `--import`.
    pub imports: Vec<String>,
    /// Optional `--file` filter.
    pub file: Option<String>,
    /// Optional `--owner` filter for `list-holes`.
    pub owner: Option<String>,
    /// Optional `--module` filter for `list-program`.
    pub module: Option<String>,
    /// Optional `--kind` filter for `list-program`.
    pub kind: Option<String>,
    /// Optional `--limit` cap.
    pub limit: Option<usize>,
    /// Pagination offset for `list-holes`.
    pub offset: usize,
    /// Optional `--max-errors` cap for `check --json`.
    pub max_errors: Option<usize>,
    /// Whether `--include-holes` was passed to `check --json`.
    pub include_holes: bool,
    /// Optional `--max-functions` cap for `inspect-hole`.
    pub max_functions: Option<usize>,
    /// Optional `--returns` query for `find-by-type`.
    pub returns: Option<String>,
    /// Optional `--takes` query for `find-by-type`.
    pub takes: Option<String>,
    /// Optional `--mode` for `cargo-verify`.
    pub mode: Option<String>,
    /// Optional test-name filter for `cargo-verify`.
    pub filter: Option<String>,
    /// Optional timeout in seconds for `cargo-verify`.
    pub timeout_secs: Option<u64>,
    /// Repeated `--fill <hole>=<expr>` specs for `fill-holes`.
    pub fills: Vec<(String, String)>,
    /// Remaining positional arguments.
    pub positionals: Vec<String>,
}

/// Parse a `usize` flag value.
fn parse_usize(flag: &str, value: &str) -> Result<usize, String> {
    value
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("`{flag}` needs a non-negative integer, got `{value}`"))
}

/// Parse a `u64` flag value.
fn parse_u64(flag: &str, value: &str) -> Result<u64, String> {
    value
        .trim()
        .parse::<u64>()
        .map_err(|_| format!("`{flag}` needs a non-negative integer, got `{value}`"))
}

/// Split a `--fill hole=expr` spec.
fn parse_fill_spec(spec: &str) -> Result<(String, String), String> {
    let Some((hole, expr)) = spec.split_once('=') else {
        return Err(format!(
            "`--fill` expects `<hole>=<expr>`, got `{spec}`"
        ));
    };
    let hole = hole.trim().trim_start_matches('?');
    if hole.is_empty() {
        return Err("`--fill` needs a hole name before `=`".to_string());
    }
    Ok((hole.to_string(), expr.to_string()))
}

/// Consume the value of a flag given either `--flag=value` or `--flag value`.
fn flag_value(
    rest: &[OsString],
    i: &mut usize,
    arg: &str,
    flag: &str,
) -> Result<String, String> {
    if let Some(val) = arg.strip_prefix(&format!("{flag}=")) {
        return Ok(val.to_string());
    }
    *i += 1;
    rest.get(*i)
        .map(|val| val.to_string_lossy().into_owned())
        .ok_or_else(|| format!("`{flag}` needs a value"))
}

/// Parse common query flags plus positional arguments.
pub(super) fn parse_query_args(rest: &[OsString], subcmd: &str) -> Result<QueryArgs, String> {
    let mut args = QueryArgs {
        project_dir: PathBuf::from("."),
        package: None,
        json: false,
        apply: false,
        imports: Vec::new(),
        file: None,
        owner: None,
        module: None,
        kind: None,
        limit: None,
        offset: 0,
        max_errors: None,
        include_holes: false,
        max_functions: None,
        returns: None,
        takes: None,
        mode: None,
        filter: None,
        timeout_secs: None,
        fills: Vec::new(),
        positionals: Vec::new(),
    };
    let mut i = 0;
    while i < rest.len() {
        let arg = rest[i].to_string_lossy().into_owned();
        if arg == "--json" {
            args.json = true;
        } else if arg == "--apply" {
            args.apply = true;
        } else if arg == "--include-holes" {
            args.include_holes = true;
        } else if arg == "--project-dir" || arg.starts_with("--project-dir=") {
            let value = flag_value(rest, &mut i, &arg, "--project-dir")?;
            if value.is_empty() {
                return Err("`--project-dir` needs a directory".to_string());
            }
            args.project_dir = PathBuf::from(value);
        } else if arg == "--package" || arg == "-p" || arg.starts_with("--package=") {
            let value = if arg == "--package" || arg == "-p" {
                flag_value(rest, &mut i, &arg, "--package")?
            } else {
                flag_value(rest, &mut i, &arg, "--package")?
            };
            args.package = Some(value);
        } else if arg == "--import" || arg.starts_with("--import=") {
            args.imports
                .push(flag_value(rest, &mut i, &arg, "--import")?);
        } else if arg == "--file" || arg.starts_with("--file=") {
            args.file = Some(flag_value(rest, &mut i, &arg, "--file")?);
        } else if arg == "--owner" || arg.starts_with("--owner=") {
            args.owner = Some(flag_value(rest, &mut i, &arg, "--owner")?);
        } else if arg == "--module" || arg.starts_with("--module=") {
            args.module = Some(flag_value(rest, &mut i, &arg, "--module")?);
        } else if arg == "--kind" || arg.starts_with("--kind=") {
            args.kind = Some(flag_value(rest, &mut i, &arg, "--kind")?);
        } else if arg == "--limit" || arg.starts_with("--limit=") {
            let value = flag_value(rest, &mut i, &arg, "--limit")?;
            args.limit = Some(parse_usize("--limit", &value)?);
        } else if arg == "--offset" || arg.starts_with("--offset=") {
            let value = flag_value(rest, &mut i, &arg, "--offset")?;
            args.offset = parse_usize("--offset", &value)?;
        } else if arg == "--max-errors" || arg.starts_with("--max-errors=") {
            let value = flag_value(rest, &mut i, &arg, "--max-errors")?;
            args.max_errors = Some(parse_usize("--max-errors", &value)?);
        } else if arg == "--max-functions" || arg.starts_with("--max-functions=") {
            let value = flag_value(rest, &mut i, &arg, "--max-functions")?;
            args.max_functions = Some(parse_usize("--max-functions", &value)?);
        } else if arg == "--returns" || arg.starts_with("--returns=") {
            args.returns = Some(flag_value(rest, &mut i, &arg, "--returns")?);
        } else if arg == "--takes" || arg.starts_with("--takes=") {
            args.takes = Some(flag_value(rest, &mut i, &arg, "--takes")?);
        } else if arg == "--mode" || arg.starts_with("--mode=") {
            args.mode = Some(flag_value(rest, &mut i, &arg, "--mode")?);
        } else if arg == "--filter" || arg.starts_with("--filter=") {
            args.filter = Some(flag_value(rest, &mut i, &arg, "--filter")?);
        } else if arg == "--timeout-secs" || arg.starts_with("--timeout-secs=") {
            let value = flag_value(rest, &mut i, &arg, "--timeout-secs")?;
            args.timeout_secs = Some(parse_u64("--timeout-secs", &value)?);
        } else if arg == "--fill" || arg.starts_with("--fill=") {
            let value = flag_value(rest, &mut i, &arg, "--fill")?;
            args.fills.push(parse_fill_spec(&value)?);
        } else if arg.starts_with('-') {
            return Err(format!("unknown `{subcmd}` flag `{arg}`"));
        } else {
            args.positionals.push(arg);
        }
        i += 1;
    }
    Ok(args)
}

/// Reject positional arguments for commands that take none.
pub(super) fn reject_positionals(args: &QueryArgs, subcmd: &str) -> Result<(), ExitCode> {
    if !args.positionals.is_empty() {
        eprintln!(
            "[dtt] unexpected arguments for `{subcmd}`: {}",
            args.positionals.join(" ")
        );
        return Err(ExitCode::from(2));
    }
    Ok(())
}

/// Serialize `value` as pretty JSON to stdout.
pub(super) fn print_json<T: Serialize>(value: &T) -> ExitCode {
    match serde_json::to_string_pretty(value) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("[dtt] cannot serialize JSON output: {err}");
            ExitCode::from(1)
        }
    }
}

/// Parse `<file>:<line>:<col>` from the right so paths containing colons still
/// parse cleanly.
pub(super) fn parse_location(spec: &str) -> Option<(&str, usize, usize)> {
    let (head, col_str) = spec.rsplit_once(':')?;
    let (file, line_str) = head.rsplit_once(':')?;
    let line = line_str.parse::<usize>().ok()?;
    let col = col_str.parse::<usize>().ok()?;
    Some((file, line, col))
}
