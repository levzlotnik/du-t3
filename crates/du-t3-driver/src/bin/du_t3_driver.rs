//! Thin zero-`rustc_private` passthrough shim for `du-t3-driver`.
//!
//! Supports both Cargo's `RUSTC_WORKSPACE_WRAPPER` protocol
//! (`du-t3-driver /path/to/rustc [rustc-args...]`) and direct invocation
//! (`du-t3-driver [rustc-args...]`). When the crate under compilation does not
//! link `du_t3` / `du_t3_core`, or when the invocation is a Cargo/user probe,
//! a proc-macro, or a build script, the shim `exec`s plain `rustc` with zero
//! `librustc_driver.so` load and zero `--cfg du_t3_driver` injection. Only DTT
//! compilations dispatch to the `rustc_private` `du-t3-driver-impl` binary.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// Detect whether `arg` looks like Cargo's wrapped `rustc` executable path.
fn is_rustc_path(arg: &str) -> bool {
    let stem = Path::new(arg)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    stem == "rustc" || stem.starts_with("rustc-")
}

/// Return `true` for Cargo/user probes and for compilations that must bypass
/// DTT analysis (proc-macros and build scripts).
fn should_passthrough(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if matches!(
            a,
            "-vV" | "--version" | "-V" | "-h" | "--help" | "--print"
        ) || a.starts_with("--print=")
        {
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
        if matches!(a, "-W" | "-C" | "-Z") && args.get(i + 1).is_some_and(|v| v == "help") {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `args` passes `--extern` for the `du_t3` facade or the `du_t3_core`
/// kernel. Recognizes both `--extern <spec>` and `--extern=<spec>`, and strips
/// any optional modifier prefix before the crate name (`noprelude:du_t3=...`,
/// `priv:du_t3=...`).
fn links_du_t3(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        let spec = if a == "--extern" {
            i += 1;
            args.get(i).map(String::as_str)
        } else {
            a.strip_prefix("--extern=")
        };
        if let Some(spec) = spec {
            let prefix = spec.split_once('=').map(|(p, _)| p).unwrap_or(spec);
            let name = prefix.rsplit_once(':').map(|(_, n)| n).unwrap_or(prefix);
            if name == "du_t3" || name == "du_t3_core" {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Whether `DU_T3_DRIVER_FORCE` requests DTT analysis even without
/// `--extern du_t3=`.
fn force_requested() -> bool {
    matches!(
        std::env::var("DU_T3_DRIVER_FORCE").ok().as_deref(),
        Some("1") | Some("true")
    )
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

/// Resolve the `du-t3-driver-impl` binary: `DU_T3_DRIVER_IMPL` env var, then a
/// sibling of this executable, then `PATH`.
fn resolve_impl() -> PathBuf {
    if let Ok(p) = std::env::var("DU_T3_DRIVER_IMPL") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut name = OsString::from("du-t3-driver-impl");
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
    PathBuf::from("du-t3-driver-impl")
}

/// Convert a finished `ExitStatus` into an `ExitCode`.
#[cfg(not(unix))]
fn code_from(status: std::process::ExitStatus) -> ExitCode {
    ExitCode::from(status.code().unwrap_or(1) as u8)
}

/// Report that `du-t3-driver-impl` could not be started.
fn report_missing_impl(impl_bin: &Path, err: &std::io::Error) {
    eprintln!(
        "[dtt] could not start `{}`: {err}\n\
         [dtt] build the compiler pass with:\n\
         [dtt]   RUSTC_BOOTSTRAP=1 cargo build -p du-t3-driver --features driver --bin du-t3-driver-impl",
        impl_bin.display()
    );
}

/// `exec` plain `rustc` with the given arguments, falling back to a child
/// process on non-Unix platforms.
fn passthrough<B: AsRef<std::ffi::OsStr>>(rustc_bin: B, args: &[String]) -> ExitCode {
    let bin = rustc_bin.as_ref();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(bin).args(args).exec();
        eprintln!(
            "[dtt] failed to execute rustc `{}`: {err}",
            bin.to_string_lossy()
        );
        ExitCode::from(1)
    }
    #[cfg(not(unix))]
    {
        match Command::new(bin).args(args).status() {
            Ok(status) => code_from(status),
            Err(err) => {
                eprintln!(
                    "[dtt] failed to execute rustc `{}`: {err}",
                    bin.to_string_lossy()
                );
                ExitCode::from(1)
            }
        }
    }
}

/// `exec` `du-t3-driver-impl` with the given arguments, falling back to a child
/// process on non-Unix platforms.
fn dispatch_impl(impl_bin: &Path, args: &[String]) -> ExitCode {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(impl_bin).args(args).exec();
        report_missing_impl(impl_bin, &err);
        ExitCode::from(1)
    }
    #[cfg(not(unix))]
    {
        match Command::new(impl_bin).args(args).status() {
            Ok(status) => code_from(status),
            Err(err) => {
                report_missing_impl(impl_bin, &err);
                ExitCode::from(1)
            }
        }
    }
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().collect();

    let (rustc_bin, rustc_args): (String, &[String]) =
        if raw_args.len() >= 2 && is_rustc_path(&raw_args[1]) {
            (raw_args[1].clone(), &raw_args[2..])
        } else {
            (
                std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string()),
                &raw_args[1..],
            )
        };

    let dispatch = !should_passthrough(rustc_args) && (links_du_t3(rustc_args) || force_requested());
    if !dispatch {
        return passthrough(&rustc_bin, rustc_args);
    }

    let impl_bin = resolve_impl();
    let mut args: Vec<String> = rustc_args.to_vec();
    if !has_sysroot(&args) {
        if let Some(sysroot) = detect_sysroot(&rustc_bin) {
            args.push("--sysroot".to_string());
            args.push(sysroot);
        }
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
    dispatch_impl(&impl_bin, &args)
}
