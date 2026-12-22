//! CLI query handler for `cargo-verify` (`check`, `test`, or `doc`).

use std::ffi::OsString;
use std::process::ExitCode;

use du_t3_driver::service::{CargoVerifyMode, WorkspaceService};

use super::args::{parse_query_args, print_json, reject_positionals};

/// Parse the `--mode` flag into a [`CargoVerifyMode`].
fn parse_mode(mode: Option<&str>) -> Result<CargoVerifyMode, String> {
    match mode.map(str::trim).unwrap_or("check") {
        "" | "check" => Ok(CargoVerifyMode::Check),
        "test" => Ok(CargoVerifyMode::Test),
        "doc" => Ok(CargoVerifyMode::Doc),
        other => Err(format!(
            "unknown verify mode `{other}`; expected `check`, `test`, or `doc`"
        )),
    }
}

/// `cargo du-t3 cargo-verify [--mode check|test|doc] [--filter <test>] [--timeout-secs N] [--json]`
pub(crate) fn run_cargo_verify(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "cargo-verify") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if let Err(code) = reject_positionals(&args, "cargo-verify") {
        return code;
    }
    let mode = match parse_mode(args.mode.as_deref()) {
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.cargo_verify(
        mode,
        args.filter.as_deref(),
        args.package.as_deref(),
        args.timeout_secs,
    ) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        let ok = result.ok;
        let code = print_json(&result);
        if code != ExitCode::SUCCESS {
            return code;
        }
        return if ok { ExitCode::SUCCESS } else { ExitCode::from(1) };
    }
    println!(
        "cargo verify {}: {} (exit {:?})",
        match mode {
            CargoVerifyMode::Check => "check",
            CargoVerifyMode::Test => "test",
            CargoVerifyMode::Doc => "doc",
        },
        if result.ok { "ok" } else { "failed" },
        result.exit_code
    );
    if !result.stdout_tail.trim().is_empty() {
        println!("--- stdout (tail) ---");
        println!("{}", result.stdout_tail.trim_end());
    }
    if !result.stderr_tail.trim().is_empty() {
        eprintln!("--- stderr (tail) ---");
        eprintln!("{}", result.stderr_tail.trim_end());
    }
    if result.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
