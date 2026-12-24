//! Runtime toolchain and component preflight (`cargo du-t3 doctor`).
//!
//! Verifies that the active `rustc` toolchain matches the exact compiler version
//! `cargo-du-t3` was built against (`BUILT_RUSTC_VERSION`) and that the
//! required `rustc-dev` (`librustc_driver`) and `rust-src` components are
//! installed in the active sysroot.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde::Serialize;

/// Structured report emitted by `cargo du-t3 doctor --json`.
#[derive(Clone, Debug, Serialize)]
pub struct DoctorReport {
    /// Whether every required check passed.
    pub ok: bool,
    /// `cargo-du-t3` crate version.
    pub cargo_du_t3_version: String,
    /// `rustc` version fingerprint baked in at build time.
    pub built_rustc: String,
    /// Active `rustc` version fingerprint discovered at runtime.
    pub active_rustc: Option<String>,
    /// Whether active `rustc` matches `built_rustc`.
    pub toolchain_match: bool,
    /// Active `rustc` sysroot path.
    pub sysroot: Option<String>,
    /// Whether `librustc_driver` (`rustc-dev`) was found in the sysroot.
    pub has_rustc_driver: bool,
    /// Whether `rust-src` / `rustc-src` was found in the sysroot.
    pub has_rust_src: bool,
    /// Actionable issue descriptions when `ok` is `false`.
    pub issues: Vec<String>,
}

/// Extract the leading `rustc <version> (<hash> <date>)` line from a raw or
/// pipe-joined `rustc -vV` string.
pub(crate) fn rustc_header(v_output: &str) -> &str {
    v_output
        .split(" | ")
        .next()
        .unwrap_or(v_output)
        .lines()
        .next()
        .unwrap_or(v_output)
        .trim()
}

/// Extract the `commit-hash: ...` field from a `rustc -vV` string, if present.
fn commit_hash(v_output: &str) -> Option<&str> {
    for part in v_output.split(" | ").flat_map(|s| s.lines()) {
        if let Some(hash) = part.trim().strip_prefix("commit-hash:") {
            return Some(hash.trim());
        }
    }
    None
}

/// Extract the `host: ...` field from a `rustc -vV` string, if present.
fn host_triple(v_output: &str) -> Option<&str> {
    for part in v_output.split(" | ").flat_map(|s| s.lines()) {
        if let Some(host) = part.trim().strip_prefix("host:") {
            return Some(host.trim());
        }
    }
    None
}

/// Query active `rustc -vV` as a single pipe-joined line matching `build.rs`.
fn query_active_rustc() -> Option<String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
    let out = Command::new(rustc).arg("-vV").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Some(text.lines().collect::<Vec<_>>().join(" | "))
}

/// Query active `rustc --print sysroot`.
fn query_sysroot() -> Option<String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
    let out = Command::new(rustc)
        .args(["--print", "sysroot"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Check whether `dir` contains a `librustc_driver` shared library.
fn dir_has_rustc_driver(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(s) = name.to_str() else {
            continue;
        };
        if s.starts_with("librustc_driver") && (s.ends_with(".so") || s.ends_with(".dylib")) {
            return true;
        }
    }
    false
}

/// Resolve the sysroot that `cargo-du-t3` uses for its own `rustc_driver`
/// passes: prefer [`crate::BUILT_SYSROOT`] when present on disk, falling back
/// to the active `rustc --print sysroot`.
pub(crate) fn resolved_sysroot() -> Option<String> {
    if !crate::BUILT_SYSROOT.is_empty()
        && Path::new(crate::BUILT_SYSROOT).join("bin/rustc").is_file()
    {
        return Some(crate::BUILT_SYSROOT.to_string());
    }
    query_sysroot()
}

/// Whether the active ambient `rustc` matches [`crate::BUILT_RUSTC_VERSION`].
pub(crate) fn active_matches_built() -> bool {
    let built = crate::BUILT_RUSTC_VERSION;
    if built == "unknown" {
        return true;
    }
    let Some(active) = query_active_rustc() else {
        return false;
    };
    let same_header = rustc_header(built) == rustc_header(&active);
    let same_hash = match (commit_hash(built), commit_hash(&active)) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    };
    same_header && same_hash
}

/// Fast preflight executed before forwarding Cargo commands.
///
/// Because `cargo-du-t3` pins `RUSTC`/`RUSTDOC` to its own built sysroot, the
/// user's ambient toolchain may be any stable Rust version. Preflight fails
/// only when `cargo-du-t3`'s own built sysroot is missing or incomplete (or
/// when no built sysroot was recorded and active `rustc` mismatches).
pub(crate) fn preflight_check() -> Result<(), String> {
    let built = crate::BUILT_RUSTC_VERSION;
    if !crate::BUILT_SYSROOT.is_empty() {
        let sr = Path::new(crate::BUILT_SYSROOT);
        if !sr.join("bin/rustc").is_file() {
            return Err(format!(
                "built toolchain sysroot `{}` is no longer present on disk (`bin/rustc` missing)\n  \
                 cargo-du-t3 was built for: {}\n  \
                 hint: reinstall that toolchain with `rustup toolchain install ... --component rustc-dev --component rust-src` \
                 or reinstall `cargo-du-t3`",
                crate::BUILT_SYSROOT,
                rustc_header(built),
            ));
        }
        return Ok(());
    }
    if built == "unknown" || active_matches_built() {
        return Ok(());
    }
    let active = query_active_rustc().unwrap_or_else(|| "<missing>".to_string());
    Err(format!(
        "toolchain mismatch:\n  \
         cargo-du-t3 was built for: {}\n  \
         active rustc is:           {}\n  \
         hint: reinstall `cargo-du-t3` against the matching toolchain",
        rustc_header(built),
        rustc_header(&active),
    ))
}

/// Collect a full [`DoctorReport`] for the environment.
pub(crate) fn collect_report() -> DoctorReport {
    let built = crate::BUILT_RUSTC_VERSION.to_string();
    let active = query_active_rustc();
    let sysroot = resolved_sysroot();

    let mut issues = Vec::new();
    let toolchain_match = active_matches_built();
    if crate::BUILT_SYSROOT.is_empty() && !toolchain_match {
        if let Some(act) = &active {
            issues.push(format!(
                "active rustc (`{}`) does not match cargo-du-t3's built rustc (`{}`)",
                rustc_header(act),
                rustc_header(&built),
            ));
        } else {
            issues.push("could not invoke `rustc -vV` from PATH / $RUSTC".to_string());
        }
    }

    let mut has_rustc_driver = false;
    let mut has_rust_src = false;
    if let Some(ref sr) = sysroot {
        let sr_path = Path::new(sr);
        let host = host_triple(&built)
            .or_else(|| active.as_deref().and_then(host_triple));
        has_rustc_driver = dir_has_rustc_driver(&sr_path.join("lib"))
            || host.is_some_and(|h| {
                dir_has_rustc_driver(&sr_path.join("lib").join("rustlib").join(h).join("lib"))
            });
        has_rust_src = sr_path.join("lib/rustlib/src/rust").is_dir()
            || sr_path.join("lib/rustlib/rustc-src").is_dir();
    } else {
        issues.push("could not determine rustc sysroot for cargo-du-t3".to_string());
    }

    if !has_rustc_driver {
        issues.push(
            "missing `rustc-dev` component (`librustc_driver` not found in sysroot); run `rustup component add rustc-dev`"
                .to_string(),
        );
    }
    if !has_rust_src {
        issues.push(
            "missing `rust-src` component in sysroot; run `rustup component add rust-src`"
                .to_string(),
        );
    }

    DoctorReport {
        ok: issues.is_empty(),
        cargo_du_t3_version: env!("CARGO_PKG_VERSION").to_string(),
        built_rustc: rustc_header(&built).to_string(),
        active_rustc: active.as_deref().map(|a| rustc_header(a).to_string()),
        toolchain_match,
        sysroot,
        has_rustc_driver,
        has_rust_src,
        issues,
    }
}

/// Execute `cargo du-t3 doctor [--json]`.
pub(crate) fn run_doctor(rest: &[OsString]) -> ExitCode {
    let mut json = false;
    for arg in rest {
        let s = arg.to_string_lossy();
        match s.as_ref() {
            "--json" => json = true,
            other => {
                eprintln!("[dtt] unknown `doctor` argument `{other}`");
                return ExitCode::from(2);
            }
        }
    }

    let report = collect_report();
    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("[dtt] cannot serialize doctor report: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        println!("cargo-du-t3 {}", report.cargo_du_t3_version);
        println!("  built rustc:   {}", report.built_rustc);
        println!(
            "  active rustc:  {} ({})",
            report.active_rustc.as_deref().unwrap_or("<missing>"),
            if report.toolchain_match {
                "matches"
            } else if !crate::BUILT_SYSROOT.is_empty() {
                "decoupled — uses built sysroot"
            } else {
                "MISMATCH"
            }
        );
        println!(
            "  sysroot:       {}",
            report.sysroot.as_deref().unwrap_or("<unknown>")
        );
        println!(
            "  rustc-dev:     {}",
            if report.has_rustc_driver { "ok" } else { "MISSING" }
        );
        println!(
            "  rust-src:      {}",
            if report.has_rust_src { "ok" } else { "MISSING" }
        );
        if !report.issues.is_empty() {
            println!("\nIssues:");
            for issue in &report.issues {
                println!("  - {issue}");
            }
        }
    }

    if report.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
