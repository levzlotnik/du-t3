//! Self-dispatching `RUSTC_WORKSPACE_WRAPPER` protocol and Cargo forwarding.
//!
//! When `cargo-du-t3` is invoked by Cargo as `RUSTC_WORKSPACE_WRAPPER`
//! (`cargo-du-t3 /path/to/rustc [rustc-args...]`) or directly as
//! `cargo-du-t3 rustc [rustc-args...]`:
//! - Probes, proc-macros, build scripts, and crates not linking `du_t3` /
//!   `du_t3_core` `exec` plain `rustc` with original `OsString` arguments and
//!   zero `--cfg du_t3_driver` injection.
//! - Crates linking `du_t3` / `du_t3_core` (or `DU_T3_DRIVER_FORCE=1`) run the
//!   in-process `rustc_driver` verification pass with `--cfg du_t3_driver`
//!   injected automatically.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use super::doctor;

/// Detect whether `arg` looks like Cargo's wrapped `rustc` executable path.
pub(crate) fn is_rustc_path(arg: &OsStr) -> bool {
    let stem = Path::new(arg)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    stem == "rustc" || stem.starts_with("rustc-")
}

/// Return `true` for Cargo/user probes and for compilations that must bypass
/// DTT analysis (proc-macros and build scripts).
pub(crate) fn should_passthrough(args: &[OsString]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].to_string_lossy();
        if matches!(
            a.as_ref(),
            "-vV" | "--version" | "-V" | "-h" | "--help" | "--print"
        ) || a.starts_with("--print=")
        {
            return true;
        }
        let next = args.get(i + 1).map(|v| v.to_string_lossy());
        if a == "--crate-type" && next.as_deref() == Some("proc-macro") {
            return true;
        }
        if a == "--crate-type=proc-macro" {
            return true;
        }
        if a == "--crate-name" && next.as_deref() == Some("build_script_build") {
            return true;
        }
        if a == "--crate-name=build_script_build" {
            return true;
        }
        if matches!(a.as_ref(), "-W" | "-C" | "-Z") && next.as_deref() == Some("help") {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `args` passes `--extern` for the `du_t3` facade or the `du_t3_core`
/// kernel. Recognizes both `--extern <spec>` and `--extern=<spec>`, and strips
/// any optional modifier prefix (`noprelude:du_t3=...`, `priv:du_t3=...`).
pub(crate) fn links_du_t3(args: &[OsString]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].to_string_lossy();
        let spec_owned: Option<String> = if a == "--extern" {
            i += 1;
            args.get(i).map(|s| s.to_string_lossy().into_owned())
        } else {
            a.strip_prefix("--extern=").map(str::to_string)
        };
        if let Some(spec) = spec_owned {
            let prefix = spec.split_once('=').map(|(p, _)| p).unwrap_or(&spec);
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
fn detect_sysroot(rustc_bin: &OsStr) -> Option<String> {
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

/// Convert a finished `ExitStatus` into an `ExitCode`.
pub(crate) fn code_from(status: std::process::ExitStatus) -> ExitCode {
    ExitCode::from(status.code().unwrap_or(1) as u8)
}

/// `exec` plain `rustc` with the exact original `OsString` arguments, falling
/// back to a child process on non-Unix platforms.
fn passthrough(rustc_bin: &OsStr, args: &[OsString]) -> ExitCode {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let err = Command::new(rustc_bin).args(args).exec();
        eprintln!(
            "[dtt] failed to execute rustc `{}`: {err}",
            rustc_bin.to_string_lossy()
        );
        ExitCode::from(1)
    }
    #[cfg(not(unix))]
    {
        match Command::new(rustc_bin).args(args).status() {
            Ok(status) => code_from(status),
            Err(err) => {
                eprintln!(
                    "[dtt] failed to execute rustc `{}`: {err}",
                    rustc_bin.to_string_lossy()
                );
                ExitCode::from(1)
            }
        }
    }
}

/// Execute `RUSTC_WORKSPACE_WRAPPER` mode for `rustc_bin` and `rustc_args`.
pub(crate) fn run_wrapper(rustc_bin: &OsStr, rustc_args: &[OsString]) -> ExitCode {
    let dispatch =
        !should_passthrough(rustc_args) && (links_du_t3(rustc_args) || force_requested());
    if !dispatch {
        return passthrough(rustc_bin, rustc_args);
    }

    let mut args: Vec<String> = Vec::with_capacity(rustc_args.len() + 6);
    args.push("cargo-du-t3".to_string());
    for arg in rustc_args {
        match arg.to_str() {
            Some(s) => args.push(s.to_string()),
            None => {
                eprintln!(
                    "[dtt] non-UTF-8 rustc argument cannot be passed to rustc_driver: `{}`",
                    arg.to_string_lossy()
                );
                return ExitCode::from(1);
            }
        }
    }

    if !has_sysroot(&args) {
        if let Some(sysroot) = detect_sysroot(rustc_bin) {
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
    crate::run(&args)
}

/// Resolve the isolated `target/du-t3` directory anchored at the Cargo
/// workspace root (falling back to relative `target/du-t3` when invoked
/// outside a Cargo project).
fn isolated_target_dir(cargo: &OsStr, rest: &[OsString]) -> PathBuf {
    let mut locate = Command::new(cargo);
    locate.args(["locate-project", "--workspace", "--message-format", "plain"]);
    let mut i = 0;
    while i < rest.len() {
        let s = rest[i].to_string_lossy();
        if s == "--manifest-path" {
            if let Some(val) = rest.get(i + 1) {
                locate.arg("--manifest-path").arg(val);
            }
            break;
        } else if s.starts_with("--manifest-path=") {
            locate.arg(&rest[i]);
            break;
        }
        i += 1;
    }
    if let Ok(out) = locate.output() {
        if out.status.success() {
            let manifest = String::from_utf8_lossy(&out.stdout);
            let manifest_path = Path::new(manifest.trim());
            if let Some(root) = manifest_path.parent() {
                return root.join("target").join("du-t3");
            }
        }
    }
    PathBuf::from("target/du-t3")
}

/// Forward `<subcmd> [rest...]` to Cargo with `RUSTC_WORKSPACE_WRAPPER` pointed
/// at this `cargo-du-t3` executable itself, pinning `CARGO`/`RUSTC`/`RUSTDOC`
/// to `cargo-du-t3`'s own built sysroot so user projects can use any stable
/// Rust toolchain without pinning `rust-toolchain.toml`.
pub(crate) fn run_cargo(subcmd: &str, rest: &[OsString]) -> ExitCode {
    if let Err(message) = doctor::preflight_check() {
        eprintln!("[dtt] {message}");
        return ExitCode::from(1);
    }
    let self_exe: PathBuf = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("cargo-du-t3"));
    let cargo = crate::built_cargo()
        .map(OsString::from)
        .or_else(|| std::env::var_os("CARGO"))
        .unwrap_or_else(|| OsString::from("cargo"));
    let mut cmd = Command::new(&cargo);
    cmd.arg(subcmd)
        .args(rest)
        .env("RUSTC_WORKSPACE_WRAPPER", &self_exe);
    crate::pin_built_toolchain(&mut cmd);
    let has_explicit_target_dir = std::env::var_os("CARGO_TARGET_DIR").is_some()
        || rest.iter().any(|a| {
            let s = a.to_string_lossy();
            s == "--target-dir" || s.starts_with("--target-dir=")
        });
    if !doctor::active_matches_built() && !has_explicit_target_dir {
        cmd.env("CARGO_TARGET_DIR", isolated_target_dir(&cargo, rest));
    }
    if matches!(subcmd, "test" | "doc") {
        let mut flags = std::env::var("RUSTDOCFLAGS").unwrap_or_default();
        if !flags.contains("du_t3_driver") {
            if !flags.is_empty() {
                flags.push(' ');
            }
            flags.push_str("--cfg du_t3_driver --check-cfg=cfg(du_t3_driver)");
            cmd.env("RUSTDOCFLAGS", flags);
        }
    }
    match cmd.status() {
        Ok(status) => code_from(status),
        Err(err) => {
            eprintln!("[dtt] failed to run `{}`: {err}", cargo.to_string_lossy());
            ExitCode::from(1)
        }
    }
}
