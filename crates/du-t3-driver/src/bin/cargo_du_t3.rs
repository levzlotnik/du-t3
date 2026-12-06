//! `cargo-du-t3` — the zero-config `du-t3` Cargo subcommand.
//!
//! Runs `cargo <subcmd> ...` with `RUSTC_WORKSPACE_WRAPPER` pointed at the
//! `du-t3-driver` shim, so every workspace crate is compiled under the DTT
//! verification pass without any per-repository configuration. Invoked either
//! as `cargo-du-t3 <subcmd> ...` or as `cargo du-t3 <subcmd> ...`.
//!
//! With `--features driver`, the same binary also hosts the in-process stdio
//! MCP server (`cargo du-t3 mcp`) and the official language server
//! (`cargo du-t3 lsp`), both of which link `rustc_driver` directly.

#![cfg_attr(feature = "driver", feature(rustc_private))]

#[cfg(feature = "driver")]
extern crate rustc_driver;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

/// Subcommands that simply forward to Cargo under the DTT wrapper.
const CARGO_SUBCOMMANDS: &[&str] = &["check", "test", "build", "clippy", "doc", "run"];

/// Resolve the `du-t3-driver` shim: `DU_T3_DRIVER` env var, then a sibling of
/// this executable, then `PATH`.
fn resolve_driver() -> PathBuf {
    if let Ok(p) = std::env::var("DU_T3_DRIVER") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut name = OsString::from("du-t3-driver");
        if cfg!(windows) {
            name.push(".exe");
        }
        if let Some(dir) = exe.parent() {
            let candidate = dir.join(&name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    PathBuf::from("du-t3-driver")
}

/// Convert a finished `ExitStatus` into an `ExitCode`.
fn code_from(status: std::process::ExitStatus) -> ExitCode {
    ExitCode::from(status.code().unwrap_or(1) as u8)
}

/// Concise help text.
fn help_text(program: &str) -> String {
    format!(
        "cargo-du-t3 {version}\n\
         Usage: {program} <subcommand> [cargo arguments...]\n\
         \n\
         Subcommands:\n\
         \x20 check    Run `cargo check` under du-t3-driver\n\
         \x20 test     Run `cargo test` under du-t3-driver\n\
         \x20 build    Run `cargo build` under du-t3-driver\n\
         \x20 clippy   Run `cargo clippy` under du-t3-driver\n\
         \x20 doc      Run `cargo doc` under du-t3-driver\n\
         \x20 run      Run `cargo run` under du-t3-driver\n\
         \x20 mcp      Run the DTT MCP server: mcp [--project-dir <dir>]\n\
         \x20 lsp      Run the DTT language server: lsp [--project-dir <dir>]\n\
         \n\
         Use `cargo du-t3 <subcommand>` to run it as a Cargo subcommand.",
        version = env!("CARGO_PKG_VERSION"),
        program = program
    )
}

/// Parse `[--project-dir <dir> | --project-dir=<dir>]`.
fn parse_optional_project_dir(rest: &[String], subcommand: &str) -> Result<Option<PathBuf>, String> {
    let mut project_dir: Option<PathBuf> = None;
    let mut index = 0;
    while index < rest.len() {
        let arg = &rest[index];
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
            return Err(format!("unknown `{subcommand}` argument `{arg}`"));
        }
        index += 1;
    }
    Ok(project_dir)
}

/// Parse `mcp [--project-dir <dir> | --project-dir=<dir>]`, defaulting to `.`.
fn parse_project_dir(rest: &[String]) -> Result<PathBuf, String> {
    Ok(parse_optional_project_dir(rest, "mcp")?.unwrap_or_else(|| PathBuf::from(".")))
}

/// Run the in-process stdio MCP server.
fn run_mcp(rest: &[String]) -> ExitCode {
    let project_dir = match parse_project_dir(rest) {
        Ok(dir) => dir,
        Err(message) => {
            eprintln!("[dtt] {message}");
            return ExitCode::from(2);
        }
    };
    #[cfg(feature = "driver")]
    {
        match du_t3_driver::mcp::run_stdio_blocking(project_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("[dtt] MCP server error: {message}");
                ExitCode::from(1)
            }
        }
    }
    #[cfg(not(feature = "driver"))]
    {
        eprintln!(
            "[dtt] `cargo du-t3 mcp` requires the driver feature (project: {}).\n\
             [dtt] rebuild with: cargo build -p du-t3-driver --features driver --bin cargo-du-t3",
            project_dir.display()
        );
        ExitCode::from(2)
    }
}

/// Run the in-process stdio language server.
///
/// `--project-dir` is optional: when omitted, the server prefers the editor's
/// `workspace_folders` / `root_uri` and falls back to the process working
/// directory.
fn run_lsp(rest: &[String]) -> ExitCode {
    let project_dir = match parse_optional_project_dir(rest, "lsp") {
        Ok(dir) => dir,
        Err(message) => {
            eprintln!("[dtt] {message}");
            return ExitCode::from(2);
        }
    };
    #[cfg(feature = "driver")]
    {
        match du_t3_driver::lsp::run_stdio(project_dir) {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("[dtt] LSP server error: {message}");
                ExitCode::from(1)
            }
        }
    }
    #[cfg(not(feature = "driver"))]
    {
        match &project_dir {
            Some(dir) => eprintln!(
                "[dtt] `cargo du-t3 lsp` requires the driver feature (project: {}).\n\
                 [dtt] rebuild with: cargo build -p du-t3-driver --features driver --bin cargo-du-t3",
                dir.display()
            ),
            None => eprintln!(
                "[dtt] `cargo du-t3 lsp` requires the driver feature.\n\
                 [dtt] rebuild with: cargo build -p du-t3-driver --features driver --bin cargo-du-t3"
            ),
        }
        ExitCode::from(2)
    }
}

/// Forward `<subcmd> [rest...]` to Cargo with the DTT wrapper installed.
fn run_cargo(subcmd: &str, rest: &[String]) -> ExitCode {
    let driver = resolve_driver();
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    match Command::new(&cargo)
        .arg(subcmd)
        .args(rest)
        .env("RUSTC_WORKSPACE_WRAPPER", &driver)
        .status()
    {
        Ok(status) => code_from(status),
        Err(err) => {
            eprintln!("[dtt] failed to run `{cargo}`: {err}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().collect();
    let program = raw_args
        .first()
        .cloned()
        .unwrap_or_else(|| "cargo-du-t3".to_string());

    let mut rest: Vec<String> = raw_args.into_iter().skip(1).collect();
    if rest.first().map(String::as_str) == Some("du-t3") {
        rest.remove(0);
    }

    let Some(subcmd) = rest.first().cloned() else {
        eprintln!("{}", help_text(&program));
        return ExitCode::from(2);
    };

    match subcmd.as_str() {
        "-h" | "--help" | "help" => {
            println!("{}", help_text(&program));
            ExitCode::SUCCESS
        }
        "-V" | "--version" => {
            println!("cargo-du-t3 {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "mcp" => run_mcp(&rest[1..]),
        "lsp" => run_lsp(&rest[1..]),
        sub if CARGO_SUBCOMMANDS.contains(&sub) => run_cargo(sub, &rest[1..]),
        _ => {
            eprintln!("[dtt] unknown subcommand `{subcmd}`");
            eprintln!("{}", help_text(&program));
            ExitCode::from(2)
        }
    }
}
