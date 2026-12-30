//! Unified `cargo-du-t3` command-line entrypoint:
//! - Self-dispatching `RUSTC_WORKSPACE_WRAPPER` (`wrapper.rs`)
//! - Cargo forwarding (`check`, `test`, `build`, `clippy`, `doc`, `run`)
//! - Direct CLI queries mirroring the 13 MCP tools (`check --json`,
//!   `list-holes`, `inspect-hole`, `fill-holes`, `list-program`, `list-domain`,
//!   `find-by-type`, `show-definition`, `suggest-arms`, `inspect-goal`, `eval`,
//!   `check-eq`, `cargo-verify`)
//! - Project scaffolding (`init`) and toolchain preflight (`doctor`)
//! - In-process stdio servers (`mcp`, `lsp`)

mod analysis;
mod doctor;
mod init;
mod query;
mod skill;
mod wrapper;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

/// Cargo subcommands forwarded under `RUSTC_WORKSPACE_WRAPPER = self`.
const CARGO_SUBCOMMANDS: &[&str] = &["check", "test", "build", "clippy", "doc", "run"];

/// Concise CLI help text.
fn help_text(program: &str) -> String {
    format!(
        "cargo-du-t3 {version}\n\
         Usage: {program} <subcommand> [arguments...]\n\
         \n\
         Cargo commands (run under the du-t3 verification pass):\n\
         \x20 check          Run `cargo check` (or `check --json` for structured diagnostics)\n\
         \x20 test           Run `cargo test`\n\
         \x20 build          Run `cargo build`\n\
         \x20 clippy         Run `cargo clippy`\n\
         \x20 doc            Run `cargo doc`\n\
         \x20 run            Run `cargo run`\n\
         \n\
         Query commands (add `--json` for machine-readable output):\n\
         \x20 check --json     Run DTT checks in-process; `--include-holes` shows holes\n\
         \x20 list-holes       Paginate named typed holes (`--file`, `--owner`, `--limit`, `--offset`)\n\
         \x20 inspect-hole     Deep-dive one hole with goals, suggestions, matchable bindings\n\
         \x20 fill-holes       Batch-test hole fills: fill-holes [--fill <hole>=<expr>]... [--apply]\n\
         \x20 list-program     Scoped program index (`--file`, `--module`, `--kind`)\n\
         \x20 list-domain      Describe a local or stdlib DTT domain in full\n\
         \x20 find-by-type     Search functions by `--returns` and/or `--takes` bounds\n\
         \x20 show-definition  Print surface definition plus enclosing `use` imports\n\
         \x20 suggest-arms     Print paste-ready match arms: suggest-arms <domain>\n\
         \x20 inspect-goal     Inspect proof goal at cursor: inspect-goal <file:line:col>\n\
         \x20 eval             Evaluate a DTT expression or surface block: eval <expr>\n\
         \x20 check-eq         Decide definitional equality: check-eq <lhs> <rhs>\n\
         \x20 cargo-verify     Run `cargo check|test|doc` under a deadline (`--mode`)\n\
         \x20 analysis         Dump compiler stage artifacts (`--stage macro|expanded|abi|dtt`, `--out-dir`)\n\
         \n\
         Project & servers:\n\
         \x20 init           Configure an existing crate or bootstrap a new one (`--with-mcp`, `--with-skill`)\n\
         \x20 doctor         Check built sysroot, `rustc-dev`, `rust-src`, and active rustc\n\
         \x20 mcp            Run the stdio MCP server: mcp [--project-dir <dir>]\n\
         \x20 lsp            Run the stdio LSP server: lsp [--project-dir <dir>]\n\
         \n\
         Use `cargo du-t3 <subcommand>` to run as a Cargo subcommand.",
        version = env!("CARGO_PKG_VERSION"),
        program = program
    )
}

/// Parse `[--project-dir <dir> | --project-dir=<dir>]`.
fn parse_optional_project_dir(rest: &[OsString], subcmd: &str) -> Result<Option<PathBuf>, String> {
    let mut project_dir: Option<PathBuf> = None;
    let mut index = 0;
    while index < rest.len() {
        let arg = rest[index].to_string_lossy();
        if let Some(value) = arg.strip_prefix("--project-dir=") {
            if value.is_empty() {
                return Err("`--project-dir` needs a directory".to_string());
            }
            project_dir = Some(PathBuf::from(value));
        } else if arg == "--project-dir" {
            index += 1;
            let Some(value) = rest.get(index) else {
                return Err("`--project-dir` needs a directory".to_string());
            };
            project_dir = Some(PathBuf::from(value));
        } else {
            return Err(format!("unknown `{subcmd}` argument `{arg}`"));
        }
        index += 1;
    }
    Ok(project_dir)
}

/// Run the in-process stdio MCP server.
fn run_mcp(rest: &[OsString]) -> ExitCode {
    let project_dir = match parse_optional_project_dir(rest, "mcp") {
        Ok(dir) => dir.unwrap_or_else(|| PathBuf::from(".")),
        Err(message) => {
            eprintln!("[dtt] {message}");
            return ExitCode::from(2);
        }
    };
    match crate::mcp::run_stdio_blocking(project_dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("[dtt] MCP server error: {message}");
            ExitCode::from(1)
        }
    }
}

/// Run the in-process stdio language server.
fn run_lsp(rest: &[OsString]) -> ExitCode {
    let project_dir = match parse_optional_project_dir(rest, "lsp") {
        Ok(dir) => dir,
        Err(message) => {
            eprintln!("[dtt] {message}");
            return ExitCode::from(2);
        }
    };
    match crate::lsp::run_stdio(project_dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("[dtt] LSP server error: {message}");
            ExitCode::from(1)
        }
    }
}

/// Unified `cargo-du-t3` entrypoint using `std::env::args_os()`.
pub fn main() -> ExitCode {
    let raw_args: Vec<OsString> = std::env::args_os().collect();

    if raw_args.len() >= 2 && wrapper::is_rustc_path(&raw_args[1]) {
        return wrapper::run_wrapper(&raw_args[1], &raw_args[2..]);
    }

    let program = raw_args
        .first()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cargo-du-t3".to_string());

    let mut rest: Vec<OsString> = raw_args.into_iter().skip(1).collect();
    if rest.first().is_some_and(|a| a == "du-t3") {
        rest.remove(0);
    }

    let Some(subcmd_os) = rest.first().cloned() else {
        eprintln!("{}", help_text(&program));
        return ExitCode::from(2);
    };
    let subcmd = subcmd_os.to_string_lossy();
    let tail = &rest[1..];

    match subcmd.as_ref() {
        "-h" | "--help" | "help" => {
            println!("{}", help_text(&program));
            ExitCode::SUCCESS
        }
        "-V" | "--version" => {
            println!("cargo-du-t3 {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "check" if tail.iter().any(|a| a == "--json") => query::run_check_json(tail),
        sub if CARGO_SUBCOMMANDS.contains(&sub) => wrapper::run_cargo(sub, tail),
        "list-holes" => query::run_list_holes(tail),
        "inspect-hole" => query::run_inspect_hole(tail),
        "fill-holes" => query::run_fill_holes(tail),
        "list-program" => query::run_list_program(tail),
        "list-domain" => query::run_list_domain(tail),
        "find-by-type" => query::run_find_by_type(tail),
        "show-definition" => query::run_show_definition(tail),
        "suggest-arms" => query::run_suggest_arms(tail),
        "inspect-goal" => query::run_inspect_goal(tail),
        "eval" => query::run_eval(tail),
        "check-eq" => query::run_check_eq(tail),
        "cargo-verify" => query::run_cargo_verify(tail),
        "analysis" => analysis::run_analysis(tail),
        "init" => init::run_init(tail),
        "doctor" => doctor::run_doctor(tail),
        "mcp" => run_mcp(tail),
        "lsp" => run_lsp(tail),
        other => {
            eprintln!("[dtt] unknown subcommand `{other}`");
            eprintln!("{}", help_text(&program));
            ExitCode::from(2)
        }
    }
}
