//! `cargo-du-t3` — the unified `rustc_driver` verifier, Cargo wrapper,
//! interactive typed-hole query CLI, LSP server, and 13-tool MCP server for
//! [`du-t3`](https://crates.io/crates/du-t3).
//!
//! Architecture:
//! - **`compat`**: single version-isolated boundary wrapping `rustc_private`
//!   APIs for the pinned `rustc 1.99.1` toolchain.
//! - **Phase 1 (`program`)**: eager collection of the crate's DTT world
//!   (`zenums`, `zstructs`, `decl_zfns`, `zfns`, `matches`, `blocks`,
//!   `struct_lits`, `attachments`, `holes`, `infer_type_impls`,
//!   `local_gate_impls`) in one unified pass over `tcx.all_impls(du_t3_core::Expr)`
//!   producing deep-embedded `ExprKind<'tcx>` trees and typed IDs.
//! - **Phase 2A (`checks::{exhaustiveness, arm_bounds, struct_lits, closed_world, termination}`)**:
//!   structural cross-checks preempting `E0046`, `E0119`, `E0271`/`E0284`,
//!   closed-world and seal-privacy enforcement via `DefId` checks, and
//!   Size-Change Termination.
//! - **Phase 2B (`checks::{sites, solver, solver_crawl, solver_return, def_eq, holes, value_param_eq}`)**:
//!   external DTT site and Pi-attachment validation, targeted `InfCx` checks
//!   on `ComputeBlock` `let` bindings (preempting `E0275` overflow),
//!   expression scrutinees, `zstruct` field RHSs, `zfn` arm / body return RHSs
//!   and return-index ATBs, concrete and non-body `IsDefEq` obligations, named
//!   typed holes (`?name`), and direct `IsDefEq` bounds on `Value`-typed
//!   parameters (`ValueParamDefEq`).
//! - **`output`**: buffered emitter wrapper that defers pre-analysis diagnostics,
//!   suppresses incidental non-`[dtt]` noise during Phase 2 probes, and filters
//!   resolution-time seal-privacy errors by primary-span containment.
//! - **`pretty`**: DTT term printer folding lowered `rustc` types back into
//!   surface syntax.
//! - **`diag`**: structured `DttDiagnostic` data model and thread-safe
//!   in-memory [`diag::DiagSink`] shared by the service layer, MCP, and LSP.
//! - **`service`**: in-process Rust API (`service::WorkspaceService`) that
//!   resolves a Cargo package against [`BUILT_SYSROOT`], runs the
//!   collector/checks on fresh worker threads, caches analyses by source
//!   fingerprint, and returns typed Rust values.
//! - **`lsp`**, **`mcp`**, **`cli`**: stdio Language Server, 13-tool Model
//!   Context Protocol server, and self-dispatching `cargo-du-t3` CLI frontend.

#![feature(rustc_private)]

extern crate rustc_ast;
extern crate rustc_driver;
extern crate rustc_errors;
extern crate rustc_hir;
extern crate rustc_infer;
extern crate rustc_interface;
extern crate rustc_middle;
extern crate rustc_session;
extern crate rustc_span;
extern crate rustc_trait_selection;

pub mod abi;
pub mod cli;
pub mod diag;
pub mod holes;
pub mod ir;
pub mod lsp;
pub mod mcp;
pub mod pretty;
pub mod program;
pub mod service;
pub mod snapshot;

mod callbacks;
mod checks;
mod compat;
mod output;

/// The `rustc -vV` fingerprint this `cargo-du-t3` binary was compiled against.
pub const BUILT_RUSTC_VERSION: &str = match option_env!("DU_T3_RUSTC_VERSION") {
    Some(v) => v,
    None => "unknown",
};

/// The `rustc` sysroot path this `cargo-du-t3` binary was compiled against.
pub const BUILT_SYSROOT: &str = match option_env!("DU_T3_BUILT_SYSROOT") {
    Some(v) => v,
    None => "",
};

/// Path to the exact `rustc` binary inside [`BUILT_SYSROOT`], when present on disk.
pub fn built_rustc() -> Option<std::path::PathBuf> {
    if BUILT_SYSROOT.is_empty() {
        return None;
    }
    let candidate = std::path::Path::new(BUILT_SYSROOT).join("bin/rustc");
    candidate.is_file().then_some(candidate)
}

/// Path to the exact `rustdoc` binary inside [`BUILT_SYSROOT`], when present on disk.
pub fn built_rustdoc() -> Option<std::path::PathBuf> {
    if BUILT_SYSROOT.is_empty() {
        return None;
    }
    let candidate = std::path::Path::new(BUILT_SYSROOT).join("bin/rustdoc");
    candidate.is_file().then_some(candidate)
}

/// Path to the exact `cargo` binary inside [`BUILT_SYSROOT`], when present on disk.
pub fn built_cargo() -> Option<std::path::PathBuf> {
    if BUILT_SYSROOT.is_empty() {
        return None;
    }
    let candidate = std::path::Path::new(BUILT_SYSROOT).join("bin/cargo");
    candidate.is_file().then_some(candidate)
}

/// Path to [`BUILT_SYSROOT`]'s shared-library directory (`<sysroot>/lib`),
/// where `libLLVM` and `librustc_driver` live side by side.
pub fn built_lib_dir() -> Option<std::path::PathBuf> {
    if BUILT_SYSROOT.is_empty() {
        return None;
    }
    let candidate = std::path::Path::new(BUILT_SYSROOT).join("lib");
    candidate.is_dir().then_some(candidate)
}

/// Pin `cmd` to run Cargo against [`BUILT_SYSROOT`]'s `cargo`, `rustc`, and
/// `rustdoc` so `cargo-du-t3` and `WorkspaceService` stay decoupled from the
/// user project's active Rust toolchain.
///
/// Also includes `<BUILT_SYSROOT>/lib` in the dynamic loader search path so
/// build scripts (`libc`, `cargo-du-t3`, etc.) that invoke `$RUSTC` under
/// Cargo's `LD_LIBRARY_PATH=<sysroot>/lib/rustlib/<host>/lib` can still load
/// `libLLVM` when `rustc-dev` is installed.
pub fn pin_built_toolchain(cmd: &mut std::process::Command) {
    if let Some(cargo) = built_cargo() {
        cmd.env("CARGO", cargo);
    }
    if let Some(rustc) = built_rustc() {
        cmd.env("RUSTC", rustc);
        cmd.env_remove("RUSTUP_TOOLCHAIN");
    }
    if let Some(rustdoc) = built_rustdoc() {
        cmd.env("RUSTDOC", rustdoc);
    }
    if let Some(lib_dir) = built_lib_dir() {
        #[cfg(target_os = "macos")]
        const LIB_PATH_VAR: &str = "DYLD_FALLBACK_LIBRARY_PATH";
        #[cfg(not(target_os = "macos"))]
        const LIB_PATH_VAR: &str = "LD_LIBRARY_PATH";

        let mut paths = Vec::new();
        paths.push(lib_dir.clone());
        if let Some(existing) = std::env::var_os(LIB_PATH_VAR) {
            for entry in std::env::split_paths(&existing) {
                if entry != lib_dir {
                    paths.push(entry);
                }
            }
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env(LIB_PATH_VAR, joined);
        }
    }
}

/// Process-wide serialization lock for every in-process `rustc_driver` pass.
static COMPILER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Acquire the process-wide compiler-pass serialization lock.
pub(crate) fn lock_compiler() -> std::sync::MutexGuard<'static, ()> {
    COMPILER_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The service lock acquisition budget in seconds (`DU_T3_LOCK_TIMEOUT_SECS`,
/// default 30).
pub(crate) fn lock_timeout() -> std::time::Duration {
    let secs = std::env::var("DU_T3_LOCK_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30);
    std::time::Duration::from_secs(secs)
}

/// Acquire `mutex` with a bounded wait, returning a clean busy error instead
/// of blocking forever.
pub(crate) fn try_lock_with_timeout<'a, T>(
    mutex: &'a std::sync::Mutex<T>,
    timeout: std::time::Duration,
    label: &str,
) -> Result<std::sync::MutexGuard<'a, T>, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match mutex.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                return Ok(poisoned.into_inner());
            }
            Err(std::sync::TryLockError::WouldBlock) => {
                if std::time::Instant::now() >= deadline {
                    return Err(format!(
                        "service busy: previous analysis is still running \
                         (timed out waiting for {label} after {}s)",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
    }
}

/// Acquire the process-wide compiler lock with a bounded wait.
pub(crate) fn try_lock_compiler(
    timeout: std::time::Duration,
) -> Result<std::sync::MutexGuard<'static, ()>, String> {
    try_lock_with_timeout(&COMPILER_LOCK, timeout, "the compiler pass")
}

/// Execute the DTT compiler pass with the given `rustc`-compatible argument vector.
pub fn run(args: &[String]) -> std::process::ExitCode {
    rustc_driver::catch_with_exit_code(|| {
        let mut cb = callbacks::DttCallbacks::new();
        rustc_driver::run_compiler(args, &mut cb);
    })
}

/// Detect the active rustc sysroot when `--sysroot` is absent, preferring
/// [`BUILT_SYSROOT`] when present on disk.
fn detect_sysroot() -> Option<String> {
    if !BUILT_SYSROOT.is_empty() && built_rustc().is_some() {
        return Some(BUILT_SYSROOT.to_string());
    }
    if let Ok(sysroot) = std::env::var("SYSROOT") {
        if !sysroot.is_empty() {
            return Some(sysroot);
        }
    }
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let out = std::process::Command::new(rustc)
        .args(["--print", "sysroot"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8(out.stdout).ok()?.trim().to_string())
}

/// Run the DTT compiler pass in-process and return its structured diagnostics.
pub fn run_collecting(args: &[String]) -> (bool, Vec<diag::DttDiagnostic>) {
    let _compiler = lock_compiler();
    let mut rustc_args = Vec::with_capacity(args.len() + 3);
    rustc_args.push("cargo-du-t3".to_string());
    rustc_args.extend_from_slice(args);
    let has_sysroot = rustc_args
        .iter()
        .any(|a| a == "--sysroot" || a.starts_with("--sysroot="));
    if !has_sysroot {
        if let Some(sysroot) = detect_sysroot() {
            rustc_args.push("--sysroot".to_string());
            rustc_args.push(sysroot);
        }
    }

    let sink = diag::DiagSink::new();
    let worker_sink = sink.clone();
    let worker = std::thread::Builder::new()
        .name("du-t3-rustc".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let mut cb = callbacks::DttCallbacks::collecting(worker_sink);
            rustc_driver::catch_fatal_errors(|| {
                rustc_driver::run_compiler(&rustc_args, &mut cb);
            })
            .is_ok()
        });

    let succeeded = match worker {
        Ok(handle) => handle.join().unwrap_or(false),
        Err(_) => false,
    };
    (succeeded, sink.snapshot())
}

/// Run `f` inside an in-process `rustc_driver` pass with the collected
/// [`program::Program`].
#[doc(hidden)]
pub fn run_with_program<R, F>(args: &[String], f: F) -> Option<R>
where
    R: Send + 'static,
    F: for<'tcx> FnOnce(rustc_middle::ty::TyCtxt<'tcx>, &program::Program<'tcx>) -> R
        + Send
        + 'static,
{
    struct InspectCallbacks<R, F> {
        f: Option<F>,
        result: std::sync::Arc<std::sync::Mutex<Option<R>>>,
    }
    impl<R: Send + 'static, F> rustc_driver::Callbacks for InspectCallbacks<R, F>
    where
        F: for<'tcx> FnOnce(rustc_middle::ty::TyCtxt<'tcx>, &program::Program<'tcx>) -> R
            + Send
            + 'static,
    {
        fn after_expansion<'tcx>(
            &mut self,
            _compiler: &rustc_interface::interface::Compiler,
            tcx: rustc_middle::ty::TyCtxt<'tcx>,
        ) -> rustc_driver::Compilation {
            if let Some(prog) = program::Program::collect(tcx) {
                if let Some(f) = self.f.take() {
                    let out = f(tcx, &prog);
                    let mut slot = self
                        .result
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    *slot = Some(out);
                }
            }
            rustc_driver::Compilation::Stop
        }
    }

    let _compiler = lock_compiler();
    let mut rustc_args = Vec::with_capacity(args.len() + 3);
    rustc_args.push("cargo-du-t3".to_string());
    rustc_args.extend_from_slice(args);
    let has_sysroot = rustc_args
        .iter()
        .any(|a| a == "--sysroot" || a.starts_with("--sysroot="));
    if !has_sysroot {
        if let Some(sysroot) = detect_sysroot() {
            rustc_args.push("--sysroot".to_string());
            rustc_args.push(sysroot);
        }
    }

    let result = std::sync::Arc::new(std::sync::Mutex::new(None));
    let worker_result = result.clone();
    let worker = std::thread::Builder::new()
        .name("du-t3-inspect".into())
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let mut cb = InspectCallbacks {
                f: Some(f),
                result: worker_result,
            };
            let _ = rustc_driver::catch_fatal_errors(|| {
                rustc_driver::run_compiler(&rustc_args, &mut cb);
            });
        });
    if let Ok(handle) = worker {
        let _ = handle.join();
    }
    let mut slot = result
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    slot.take()
}

/// Pass straight through to plain `rustc_driver` (no DTT callbacks).
pub fn run_passthrough(args: &[String]) -> std::process::ExitCode {
    struct NoopCallbacks;
    impl rustc_driver::Callbacks for NoopCallbacks {}

    rustc_driver::catch_with_exit_code(|| {
        let mut cb = NoopCallbacks;
        rustc_driver::run_compiler(args, &mut cb);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_built_toolchain_sets_loader_lib_path() {
        let lib_dir = built_lib_dir().expect("BUILT_SYSROOT/lib must exist");
        #[cfg(target_os = "macos")]
        const LIB_PATH_VAR: &str = "DYLD_FALLBACK_LIBRARY_PATH";
        #[cfg(not(target_os = "macos"))]
        const LIB_PATH_VAR: &str = "LD_LIBRARY_PATH";

        let mut cmd = std::process::Command::new("rustc");
        pin_built_toolchain(&mut cmd);

        let val = cmd
            .get_envs()
            .find_map(|(k, v)| (k == LIB_PATH_VAR).then_some(v))
            .flatten()
            .expect("pin_built_toolchain must set dynamic loader library path");
        let entries: Vec<_> = std::env::split_paths(val).collect();
        assert_eq!(
            entries.first(),
            Some(&lib_dir),
            "expected built_lib_dir() first in {LIB_PATH_VAR}: {entries:?}"
        );
    }
}
