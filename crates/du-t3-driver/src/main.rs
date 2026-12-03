//! Entry point for `du-t3-driver`.
//!
//! Supports both direct invocation (`du-t3-driver [rustc-args...]`) and Cargo's
//! `RUSTC_WORKSPACE_WRAPPER` protocol (`du-t3-driver /path/to/rustc [rustc-args...]`).
//! Automatically injects `--sysroot` when absent, passes `--cfg du_t3_driver` on
//! DTT compilations, and passes non-compile probes (`-vV`, `--print`) straight
//! through to `rustc_driver`.

#![feature(rustc_private)]

extern crate rustc_driver;

use std::path::Path;
use std::process::{Command, ExitCode};

/// Detect the active rustc sysroot when `--sysroot` is absent.
fn detect_sysroot(rustc_bin: &str) -> Option<String> {
    if let Ok(sr) = std::env::var("SYSROOT") {
        return Some(sr);
    }
    let out = Command::new(rustc_bin)
        .args(["--print", "sysroot"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8(out.stdout).ok()?;
    Some(s.trim().to_string())
}

/// Detect whether `arg` looks like Cargo's wrapped `rustc` executable path.
fn is_rustc_path(arg: &str) -> bool {
    let stem = Path::new(arg)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    stem == "rustc" || stem.starts_with("rustc-")
}

/// Return `true` when this invocation is a Cargo metadata probe (`-vV`,
/// `--version`, `--print`) or builds a proc-macro / build script that should
/// bypass DTT analysis.
fn should_passthrough(args: &[String]) -> bool {
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-vV" || a == "--version" || a == "-V" || a == "--print" || a.starts_with("--print=") {
            return true;
        }
        if a == "--crate-type" && args.get(i + 1).is_some_and(|t| t == "proc-macro") {
            return true;
        }
        if a == "--crate-type=proc-macro" {
            return true;
        }
        if a == "--crate-name" && args.get(i + 1).is_some_and(|n| n == "build_script_build") {
            return true;
        }
        if a == "--crate-name=build_script_build" {
            return true;
        }
        i += 1;
    }
    false
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().collect();

    let (rustc_bin, mut args) = if raw_args.len() >= 2 && is_rustc_path(&raw_args[1]) {
        let mut a = Vec::with_capacity(raw_args.len() - 1);
        a.push(raw_args[0].clone());
        a.extend_from_slice(&raw_args[2..]);
        (raw_args[1].clone(), a)
    } else {
        ("rustc".to_string(), raw_args)
    };

    let has_sysroot = args
        .iter()
        .any(|a| a == "--sysroot" || a.starts_with("--sysroot="));
    if !has_sysroot {
        if let Some(sysroot) = detect_sysroot(&rustc_bin) {
            args.push("--sysroot".to_string());
            args.push(sysroot);
        }
    }

    if should_passthrough(&args) {
        return du_t3_driver::run_passthrough(&args);
    }

    let has_driver_cfg = args
        .windows(2)
        .any(|w| w[0] == "--cfg" && w[1] == "du_t3_driver");
    if !has_driver_cfg {
        args.push("--cfg".to_string());
        args.push("du_t3_driver".to_string());
    }

    du_t3_driver::run(&args)
}
