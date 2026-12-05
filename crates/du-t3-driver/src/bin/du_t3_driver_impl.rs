//! `du-t3-driver-impl` — the `rustc_private` compiler pass behind the thin
//! `du-t3-driver` shim.
//!
//! Accepts direct `rustc`-compatible arguments (and tolerates a leading `rustc`
//! argument for `RUSTC_WORKSPACE_WRAPPER`-style calls), fills in `--sysroot`
//! and `--cfg du_t3_driver` when absent, and runs the Phase 1/2A/2B/3 callbacks.

#![feature(rustc_private)]

extern crate rustc_driver;

use std::path::Path;
use std::process::{Command, ExitCode};

/// Detect whether `arg` looks like Cargo's wrapped `rustc` executable path.
fn is_rustc_path(arg: &str) -> bool {
    let stem = Path::new(arg)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    stem == "rustc" || stem.starts_with("rustc-")
}

/// Return `true` when this invocation only probes compiler metadata.
fn should_passthrough(args: &[String]) -> bool {
    args.iter().any(|a| {
        matches!(
            a.as_str(),
            "-vV" | "--version" | "-V" | "-h" | "--help" | "--print"
        ) || a.starts_with("--print=")
    })
}

/// Detect the active rustc sysroot when `--sysroot` is absent.
fn detect_sysroot(rustc_bin: &str) -> Option<String> {
    if let Ok(sr) = std::env::var("SYSROOT") {
        if !sr.is_empty() {
            return Some(sr);
        }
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

/// Whether `--sysroot` / `--sysroot=*` is already present.
fn has_sysroot(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == "--sysroot" || a.starts_with("--sysroot="))
}

/// Whether `--cfg du_t3_driver` is already present.
fn has_driver_cfg(args: &[String]) -> bool {
    args.windows(2)
        .any(|w| w[0] == "--cfg" && w[1] == "du_t3_driver")
        || args.iter().any(|a| a == "--cfg=du_t3_driver")
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().collect();

    let mut args: Vec<String> = Vec::with_capacity(raw_args.len());
    args.push(raw_args.first().cloned().unwrap_or_default());

    let rustc_bin = if raw_args.len() >= 2 && is_rustc_path(&raw_args[1]) {
        args.extend_from_slice(&raw_args[2..]);
        raw_args[1].clone()
    } else {
        args.extend_from_slice(&raw_args[1..]);
        std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string())
    };

    if !has_sysroot(&args) {
        if let Some(sysroot) = detect_sysroot(&rustc_bin) {
            args.push("--sysroot".to_string());
            args.push(sysroot);
        }
    }

    if should_passthrough(&args) {
        return du_t3_driver::run_passthrough(&args);
    }

    if !has_driver_cfg(&args) {
        args.push("--cfg".to_string());
        args.push("du_t3_driver".to_string());
    }
    if !args
        .iter()
        .any(|a| a == "--check-cfg=cfg(du_t3_driver)")
    {
        args.push("--check-cfg=cfg(du_t3_driver)".to_string());
    }

    du_t3_driver::run(&args)
}
