//! Dependency-only Cargo build for the in-process analysis service.
//!
//! [`build_dependencies`] runs a bounded `cargo check --message-format=json`
//! in an isolated target directory and stops the nested Cargo the moment
//! every direct dependency artifact — plus the target package's
//! `build-script-executed` message when it declares a `build.rs` — has been
//! observed, so the target crate's own sources are never compiled by the
//! nested run. Exact `--extern` artifact paths are extracted directly from
//! Cargo's `compiler-artifact` messages.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use super::context::{PackageInfo, cargo_bin, clean_cargo_env};
use super::process;

/// A resolved direct dependency.
#[derive(Clone, Debug)]
pub(crate) struct DepInfo {
    /// The `--extern` name user code refers to the dependency by.
    pub(crate) extern_name: String,
    /// Exact Cargo package id.
    pub(crate) pkg_id: String,
    /// Library target name of the dependency package.
    pub(crate) lib_name: String,
}

/// All dependency artifacts discovered from one dependency-only
/// `cargo check --message-format=json` run.
pub(crate) struct BuiltDeps {
    /// Direct dependencies mapped by `--extern` name.
    pub(crate) direct: BTreeMap<String, PathBuf>,
    /// All dependency artifacts (direct and transitive) emitted by Cargo.
    pub(crate) all_artifacts: Vec<PathBuf>,
    /// `--cfg` values emitted by the target package's `build.rs` through
    /// `cargo:rustc-cfg` / `cargo::rustc-check-cfg` directives (empty when
    /// the package has no build script). Forwarded into `rustc_args` so
    /// `cfg`-gated user code analyzes exactly as Cargo would compile it.
    pub(crate) build_script_cfgs: Vec<String>,
}

/// Whether a `cargo metadata` target is a library-shaped target.
pub(crate) fn target_is_lib(target: &Value) -> bool {
    target
        .get("kind")
        .and_then(Value::as_array)
        .is_some_and(|kinds| {
            kinds.iter().filter_map(Value::as_str).any(|kind| {
                matches!(
                    kind,
                    "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro"
                )
            })
        })
}

/// Whether a `cargo metadata` target is a `proc-macro`.
pub(crate) fn target_is_proc_macro(target: &Value) -> bool {
    target
        .get("kind")
        .and_then(Value::as_array)
        .is_some_and(|kinds| {
            kinds
                .iter()
                .filter_map(Value::as_str)
                .any(|kind| kind == "proc-macro")
        })
}

/// Build dependencies into `service_target_dir` via a dependency-only
/// `cargo check --message-format=json` run.
///
/// The nested Cargo runs in its own Unix process group under a wall-clock
/// deadline (`DU_T3_CARGO_TIMEOUT_SECS`, default 300s) and is stopped the
/// moment every direct dependency artifact — plus the target package's
/// `build-script-executed` message when it declares a `build.rs` — has been
/// observed, so Cargo never spends time compiling the target crate's own
/// `src/lib.rs` with plain `rustc`. If Cargo exits before every dependency
/// artifact is seen (for example a dependency failed to compile), the error
/// carries the captured stderr.
pub(crate) fn build_dependencies(
    package: &PackageInfo,
    deps: &[DepInfo],
    service_target_dir: &Path,
    project_dir: &Path,
    offline: bool,
) -> Result<BuiltDeps, String> {
    if deps.is_empty() && !package.has_build_script {
        return Ok(BuiltDeps {
            direct: BTreeMap::new(),
            all_artifacts: Vec::new(),
            build_script_cfgs: Vec::new(),
        });
    }

    let timeout = Duration::from_secs(process::env_timeout_secs("DU_T3_CARGO_TIMEOUT_SECS", 300));
    let stream = run_cargo_check_json(
        package,
        deps,
        service_target_dir,
        project_dir,
        offline,
        timeout,
    )?;

    if stream.timed_out {
        let stderr = stream.stderr_tail.trim();
        return Err(format!(
            "dependency build timed out after {}s and was killed:\n{stderr}",
            timeout.as_secs()
        ));
    }

    let mut direct = BTreeMap::new();
    let mut missing: Vec<String> = Vec::new();
    for dep in deps {
        let key = (dep.pkg_id.clone(), dep.lib_name.clone());
        match stream.by_pkg.get(&key) {
            Some(path) => {
                direct.insert(dep.extern_name.clone(), path.clone());
            }
            None => missing.push(format!(
                "`{}` (package `{}`)",
                dep.extern_name, dep.pkg_id
            )),
        }
    }
    if !missing.is_empty() {
        let stderr = stream.stderr_tail.trim();
        return Err(format!(
            "dependencies {} were not emitted by `cargo check` into {}:\n{stderr}",
            missing.join(", "),
            service_target_dir.display()
        ));
    }
    if package.has_build_script && !stream.build_script_seen && !stream.stopped_early {
        let stderr = stream.stderr_tail.trim();
        return Err(format!(
            "the target package's build script did not complete under `cargo check`:\n{stderr}"
        ));
    }

    Ok(BuiltDeps {
        direct,
        all_artifacts: stream.all_artifacts,
        build_script_cfgs: stream.build_script_cfgs,
    })
}

/// The raw result of one dependency-only `cargo check` stream.
struct CargoCheckStream {
    /// Dependency artifacts keyed by `(package id, lib name)`.
    by_pkg: HashMap<(String, String), PathBuf>,
    /// All artifact paths Cargo emitted (direct and transitive).
    all_artifacts: Vec<PathBuf>,
    /// `--cfg` values from the target's `build-script-executed` message.
    build_script_cfgs: Vec<String>,
    /// Whether the target's `build-script-executed` message was observed.
    build_script_seen: bool,
    /// Whether the line callback ended the stream early.
    stopped_early: bool,
    /// Tail-captured stderr for clean error reporting.
    stderr_tail: String,
    /// Whether the deadline watchdog fired.
    timed_out: bool,
}

/// Run `cargo check --message-format=json` for `package` inside
/// `service_target_dir`, streaming Cargo's JSON messages and stopping as soon
/// as every direct dependency artifact — plus the target's
/// `build-script-executed` when `package.has_build_script` — has been
/// observed, so the target crate itself is never compiled by the nested run.
fn run_cargo_check_json(
    package: &PackageInfo,
    deps: &[DepInfo],
    service_target_dir: &Path,
    project_dir: &Path,
    offline: bool,
    timeout: Duration,
) -> Result<CargoCheckStream, String> {
    let mut cmd = Command::new(cargo_bin());
    cmd.arg("check")
        .arg("--manifest-path")
        .arg(&package.manifest_path)
        .arg("--target-dir")
        .arg(service_target_dir)
        .arg("--message-format=json")
        .current_dir(project_dir);
    if package.target.is_lib {
        cmd.arg("--lib");
    } else {
        cmd.arg("--bin").arg(&package.target.name);
    }
    if offline {
        cmd.arg("--offline");
    }
    clean_cargo_env(&mut cmd);

    let target_id = package.id.clone();
    let wait_for_build_script = package.has_build_script;
    let mut wanted: BTreeMap<(String, String), String> = deps
        .iter()
        .map(|dep| {
            (
                (dep.pkg_id.clone(), dep.lib_name.clone()),
                dep.extern_name.clone(),
            )
        })
        .collect();
    let mut by_pkg: HashMap<(String, String), PathBuf> = HashMap::new();
    let mut all_artifacts: Vec<PathBuf> = Vec::new();
    let mut build_script_cfgs: Vec<String> = Vec::new();
    let mut build_script_seen = false;

    let stream = process::stream_bounded(&mut cmd, timeout, &mut |line| {
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            return false;
        };
        match msg.get("reason").and_then(Value::as_str) {
            Some("compiler-artifact") => {
                collect_compiler_artifact(
                    &msg,
                    &target_id,
                    &mut wanted,
                    &mut by_pkg,
                    &mut all_artifacts,
                );
            }
            Some("build-script-executed") => {
                if msg.get("package_id").and_then(Value::as_str) == Some(target_id.as_str()) {
                    collect_build_script_cfgs(&msg, &mut build_script_cfgs);
                    build_script_seen = true;
                }
            }
            _ => {}
        }
        wanted.is_empty() && (!wait_for_build_script || build_script_seen)
    })
    .map_err(|err| format!("cannot run cargo check: {err}"))?;

    Ok(CargoCheckStream {
        by_pkg,
        all_artifacts,
        build_script_cfgs,
        build_script_seen,
        stopped_early: stream.stopped_early,
        stderr_tail: stream.stderr_tail,
        timed_out: stream.timed_out,
    })
}

/// Record one Cargo `compiler-artifact` message, marking a direct dependency
/// satisfied when its exact `(package id, lib name)` artifact appears. The
/// target package's own artifact is ignored: it is never a dependency.
fn collect_compiler_artifact(
    msg: &Value,
    target_id: &str,
    wanted: &mut BTreeMap<(String, String), String>,
    by_pkg: &mut HashMap<(String, String), PathBuf>,
    all_artifacts: &mut Vec<PathBuf>,
) {
    let Some(pkg_id) = msg.get("package_id").and_then(Value::as_str) else {
        return;
    };
    if pkg_id == target_id {
        return;
    }
    let Some(target) = msg.get("target") else {
        return;
    };
    if !target_is_lib(target) {
        return;
    }
    let Some(target_name) = target.get("name").and_then(Value::as_str) else {
        return;
    };
    let Some(filenames) = msg.get("filenames").and_then(Value::as_array) else {
        return;
    };
    let is_proc_macro = target_is_proc_macro(target);
    if let Some(artifact) = select_artifact_filename(filenames, is_proc_macro) {
        all_artifacts.push(artifact.clone());
        by_pkg.insert((pkg_id.to_string(), target_name.to_string()), artifact);
        wanted.remove(&(pkg_id.to_string(), target_name.to_string()));
    }
}

/// Collect `--cfg` values from a `build-script-executed` message.
///
/// Cargo reports build-script `cfg` directives in the `cfgs` array (and in
/// `check_cfgs` on toolchains that expose them separately); both are
/// forwarded verbatim into the in-process `rustc_args`. The message's
/// `out_dir` is intentionally NOT forwarded: `rustc_driver::run_compiler`
/// runs in-process, and setting `OUT_DIR` would mutate process-global
/// environment (unsafe in edition 2024). The full manifest/target/build-script
/// pipeline remains available through `WorkspaceService::cargo_check_full`.
fn collect_build_script_cfgs(msg: &Value, out: &mut Vec<String>) {
    for key in ["cfgs", "check_cfgs"] {
        let Some(values) = msg.get(key).and_then(Value::as_array) else {
            continue;
        };
        for value in values.iter().filter_map(Value::as_str) {
            if !out.iter().any(|existing| existing == value) {
                out.push(value.to_string());
            }
        }
    }
}

/// The dynamic-library suffix for proc-macro crates on this platform.
fn proc_macro_suffix() -> &'static str {
    if cfg!(target_os = "macos") {
        ".dylib"
    } else if cfg!(target_os = "windows") {
        ".dll"
    } else {
        ".so"
    }
}

/// Choose the exact linkable artifact from a Cargo `compiler-artifact` message's
/// `filenames` array.
fn select_artifact_filename(filenames: &[Value], is_proc_macro: bool) -> Option<PathBuf> {
    if is_proc_macro {
        let suffix = proc_macro_suffix();
        return filenames
            .iter()
            .filter_map(Value::as_str)
            .find(|f| f.ends_with(suffix))
            .map(PathBuf::from);
    }
    let mut rmeta: Option<PathBuf> = None;
    for path in filenames.iter().filter_map(Value::as_str) {
        if path.ends_with(".rlib") {
            return Some(PathBuf::from(path));
        }
        if path.ends_with(".rmeta") && rmeta.is_none() {
            rmeta = Some(PathBuf::from(path));
        }
    }
    rmeta
}