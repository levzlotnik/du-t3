//! CLI query handlers for `check --json`, `eval`, and `check-eq`.

use std::ffi::OsString;
use std::process::ExitCode;

use du_t3_driver::service::WorkspaceService;

use super::args::{parse_query_args, print_json, reject_positionals};

/// `cargo du-t3 check --json [--file <f>] [--include-holes] [--max-errors N]`
pub(crate) fn run_check_json(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "check --json") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if let Err(code) = reject_positionals(&args, "check --json") {
        return code;
    }
    let service = WorkspaceService::new(args.project_dir);
    let max_errors = args.max_errors.unwrap_or(50);
    let result = match service.check(
        args.file.as_deref(),
        args.include_holes,
        max_errors,
        args.package.as_deref(),
    ) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    let ok = result.ok;
    let code = print_json(&result);
    if code != ExitCode::SUCCESS {
        return code;
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// `cargo du-t3 eval <expr> [--import <path>]... [--json]`
pub(crate) fn run_eval(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "eval") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 1 {
        eprintln!("[dtt] usage: cargo du-t3 eval <expr> [--import <path>]... [--json]");
        return ExitCode::from(2);
    }
    let expr = &args.positionals[0];
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.eval(expr, &args.imports, args.package.as_deref()) {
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
    if result.ok {
        let norm = result.normalized.as_deref().unwrap_or("<unknown>");
        match &result.inferred_type {
            Some(ty) => println!("{norm} : {ty}"),
            None => println!("{norm}"),
        }
        ExitCode::SUCCESS
    } else {
        eprintln!(
            "[dtt] eval failed: {}",
            result.error.as_deref().unwrap_or("unknown error")
        );
        ExitCode::from(1)
    }
}

/// `cargo du-t3 check-eq <lhs> <rhs> [--import <path>]... [--json]`
pub(crate) fn run_check_eq(rest: &[OsString]) -> ExitCode {
    let args = match parse_query_args(rest, "check-eq") {
        Ok(args) => args,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(2);
        }
    };
    if args.positionals.len() != 2 {
        eprintln!(
            "[dtt] usage: cargo du-t3 check-eq <lhs> <rhs> [--import <path>]... [--json]"
        );
        return ExitCode::from(2);
    }
    let service = WorkspaceService::new(args.project_dir);
    let result = match service.check_eq(
        &args.positionals[0],
        &args.positionals[1],
        &args.imports,
        args.package.as_deref(),
    ) {
        Ok(result) => result,
        Err(err) => {
            eprintln!("[dtt] {err}");
            return ExitCode::from(1);
        }
    };
    if args.json {
        let ok_eq = result.ok && result.equal;
        let code = print_json(&result);
        if code != ExitCode::SUCCESS {
            return code;
        }
        return if ok_eq {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    if !result.ok {
        eprintln!(
            "[dtt] check-eq failed: {}",
            result.error.as_deref().unwrap_or("unknown error")
        );
        return ExitCode::from(1);
    }
    if result.equal {
        let norm = result.lhs_normalized.as_deref().unwrap_or(&result.lhs);
        println!("equal ({norm})");
        ExitCode::SUCCESS
    } else {
        println!(
            "not equal:\n  lhs: {}\n  rhs: {}",
            result.lhs_normalized.as_deref().unwrap_or(&result.lhs),
            result.rhs_normalized.as_deref().unwrap_or(&result.rhs),
        );
        if let Some(note) = &result.note {
            println!("note: {note}");
        }
        ExitCode::from(1)
    }
}
