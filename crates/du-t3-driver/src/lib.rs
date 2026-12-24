//! `du-t3-driver` — the proactive `rustc_driver` verification and diagnostics
//! pass for the uniform `{formation, intro, elim, conv}` DTT ABI.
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
//!   closing `InferType` & `Gate`, and checking Size-Change Termination.
//! - **Phase 2B (`checks::{solver, solver_crawl, def_eq, holes, value_param_eq}`)**:
//!   targeted `InfCx` checks on `ComputeBlock` `let` bindings (preempting
//!   `E0275` overflow), expression scrutinees, `zstruct` field RHSs, `zfn` arm
//!   return RHSs, concrete `IsDefEq` obligations, named typed holes (`?name`),
//!   and direct `IsDefEq` bounds on `Value`-typed parameters (`ValueParamDefEq`).
//! - **Phase 3 (`emitter`)**: `DttEmitter` wrapper for remaining userspace
//!   `analysis` diagnostics (concrete `IsDefEq`, external calls, `E0603`).
//! - **`pretty`**: the `driver`-gated DTT term printer folding lowered `rustc`
//!   types back into surface syntax.
//! - **`diag`**: the `rustc_private`-free structured `DttDiagnostic` data model
//!   and thread-safe in-memory [`diag::DiagSink`] shared by the in-process
//!   service layer, MCP, and LSP (no subprocess and no temporary JSON files).
//! - **`service`**: the in-process Rust API (`service::WorkspaceService`)
//!   that resolves a Cargo package against [`BUILT_SYSROOT`], runs the
//!   collector/checks on fresh worker threads, caches analyses by source
//!   fingerprint, and returns typed Rust values (including hover and inlay-hint
//!   data).
//!
//! Primary entry points for the `driver`-gated compiler pass:
//! - `run` and `run_passthrough` are single-shot CLI entry points: they run
//!   `rustc` on the current process (the `cargo-du-t3` CLI and the
//!   Cargo passthrough path) and must not be called concurrently with an
//!   in-process service pass.
//! - `run_collecting` runs `rustc_driver` on a fresh worker thread with a
//!   silent emitter and returns the structured diagnostics directly as typed
//!   Rust values, so library callers never spawn a subprocess. It holds the
//!   `lock_compiler` guard for its whole runtime.
//!
//! Service callers acquire the same lock through the bounded
//! `try_lock_compiler` / `try_lock_with_timeout` helpers, which poll with
//! short sleeps, recover poisoned locks, and return a clean `service busy`
//! error instead of blocking forever behind a wedged pass.

#![cfg_attr(feature = "driver", feature(rustc_private))]

#[cfg(feature = "driver")]
extern crate rustc_ast;
#[cfg(feature = "driver")]
extern crate rustc_driver;
#[cfg(feature = "driver")]
extern crate rustc_errors;
#[cfg(feature = "driver")]
extern crate rustc_hir;
#[cfg(feature = "driver")]
extern crate rustc_infer;
#[cfg(feature = "driver")]
extern crate rustc_interface;
#[cfg(feature = "driver")]
extern crate rustc_middle;
#[cfg(feature = "driver")]
extern crate rustc_session;
#[cfg(feature = "driver")]
extern crate rustc_span;
#[cfg(feature = "driver")]
extern crate rustc_trait_selection;

pub mod diag;

#[cfg(feature = "driver")]
pub mod pretty;

#[cfg(feature = "driver")]
mod callbacks;
#[cfg(feature = "driver")]
mod checks;
#[cfg(feature = "driver")]
mod compat;
#[cfg(feature = "driver")]
mod emitter;
#[cfg(feature = "driver")]
pub mod holes;
#[cfg(feature = "driver")]
pub mod program;
#[cfg(feature = "driver")]
pub mod service;

/// The `rustc -vV` fingerprint this `du-t3-driver` binary was compiled against.
pub const BUILT_RUSTC_VERSION: &str = match option_env!("DU_T3_RUSTC_VERSION") {
    Some(v) => v,
    None => "unknown",
};

/// The `rustc` sysroot path this `du-t3-driver` binary was compiled against.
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

/// Pin `cmd` to run Cargo against [`BUILT_SYSROOT`]'s `rustc` and `rustdoc` so
/// `cargo-du-t3` and `WorkspaceService` stay decoupled from the user project's
/// active Rust toolchain.
pub fn pin_built_toolchain(cmd: &mut std::process::Command) {
    if let Some(rustc) = built_rustc() {
        cmd.env("RUSTC", rustc);
        cmd.env_remove("RUSTUP_TOOLCHAIN");
    }
    if let Some(rustdoc) = built_rustdoc() {
        cmd.env("RUSTDOC", rustdoc);
    }
}

/// Process-wide serialization lock for every in-process `rustc_driver` pass.
///
/// `rustc_driver::run_compiler` mutates process-global compiler state (session
/// globals, the diagnostic context, and the source map), so two concurrent
/// passes in one process can corrupt each other. Every in-process pass —
/// `run_collecting`, the service's `analyze_crate` / `normalize` / `check_eq`
/// queries, and their MCP/LSP callers — acquires this lock first. The
/// single-shot `run` / `run_passthrough` CLI entry points own the process for
/// their whole lifetime and are never invoked alongside a service query.
#[cfg(feature = "driver")]
static COMPILER_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Acquire the process-wide compiler-pass serialization lock.
///
/// A poisoned lock is recovered transparently: the previous holder panicked
/// while running a compiler pass, but the mutex only guards the invariant
/// "one `run_compiler` invocation at a time", which a panic cannot violate.
#[cfg(feature = "driver")]
pub(crate) fn lock_compiler() -> std::sync::MutexGuard<'static, ()> {
    COMPILER_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The service lock acquisition budget in seconds (`DU_T3_LOCK_TIMEOUT_SECS`,
/// default 30).
#[cfg(feature = "driver")]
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
///
/// The lock is polled with short sleeps, a poisoned lock is recovered via
/// `into_inner()` (the previous holder panicked, but the guarded invariant
/// survives), and exceeding `timeout` yields
/// `Err("service busy: previous analysis is still running (timed out waiting
/// for {label})")` so MCP/LSP callers can surface an explicit busy error
/// rather than hang behind a wedged pass.
#[cfg(feature = "driver")]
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
///
/// Used by every in-process service query (`analyze_crate`, `eval`,
/// `check_eq`) so a wedged pass surfaces as an explicit busy error instead of
/// hanging the caller forever. The single-shot CLI entry points keep using
/// the infallible [`lock_compiler`].
#[cfg(feature = "driver")]
pub(crate) fn try_lock_compiler(
    timeout: std::time::Duration,
) -> Result<std::sync::MutexGuard<'static, ()>, String> {
    try_lock_with_timeout(&COMPILER_LOCK, timeout, "the compiler pass")
}

/// Execute `du-t3-driver` with the given `rustc`-compatible argument vector.
///
/// `args` includes the leading program name, exactly as received by the
/// `du-t3-driver-impl` binary.
#[cfg(feature = "driver")]
pub fn run(args: &[String]) -> std::process::ExitCode {
    rustc_driver::catch_with_exit_code(|| {
        let mut cb = callbacks::DttCallbacks::new();
        rustc_driver::run_compiler(args, &mut cb);
    })
}

/// Detect the active rustc sysroot when `--sysroot` is absent.
#[cfg(feature = "driver")]
fn detect_sysroot() -> Option<String> {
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
///
/// `args` is a plain `rustc`-style argument vector *without* a leading program
/// name (the same shape accepted by `Cargo`/`rustc` after the executable).
/// `--sysroot` is injected automatically when absent, and a fresh worker thread
/// runs `rustc_driver` with a silent emitter, so repeated calls neither leak
/// thread-local compiler state nor write to the caller's stdout/stderr.
///
/// Returns `(succeeded, diagnostics)`, where `succeeded` is `true` only when
/// `rustc_driver` completed without aborting on errors.
///
/// The pass holds the crate-private `lock_compiler` guard for its whole
/// runtime, so concurrent in-process callers serialize instead of racing on
/// rustc's global state.
#[cfg(feature = "driver")]
pub fn run_collecting(args: &[String]) -> (bool, Vec<diag::DttDiagnostic>) {
    let _compiler = lock_compiler();
    let mut rustc_args = Vec::with_capacity(args.len() + 3);
    rustc_args.push("du-t3-driver".to_string());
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

/// Run `f` inside an in-process `rustc_driver` pass (serialized under
/// `COMPILER_LOCK` on a 16 MB worker thread) with the collected [`program::Program`].
#[cfg(feature = "driver")]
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
    rustc_args.push("du-t3-driver".to_string());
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

/// Pass straight through to plain `rustc_driver` (no DTT callbacks) — used for
/// Cargo `--print` / `-vV` probes and build-script / proc-macro invocations
/// under `RUSTC_WORKSPACE_WRAPPER`.
#[cfg(feature = "driver")]
pub fn run_passthrough(args: &[String]) -> std::process::ExitCode {
    struct NoopCallbacks;
    impl rustc_driver::Callbacks for NoopCallbacks {}

    rustc_driver::catch_with_exit_code(|| {
        let mut cb = NoopCallbacks;
        rustc_driver::run_compiler(args, &mut cb);
    })
}
