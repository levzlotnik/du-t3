//! `du-t3-driver` — the proactive `rustc_driver` verification and diagnostics
//! pass for the uniform `{formation, intro, elim, conv}` DTT ABI.
//!
//! Architecture:
//! - **`compat`**: single version-isolated boundary wrapping `rustc_private`
//!   APIs for the pinned `rustc 1.99.1` toolchain.
//! - **Phase 1 (`program`)**: eager collection of the crate's DTT world
//!   (`domains`, `functions`, `infer_type_impls`, `local_gate_impls`) via a
//!   single `tcx.all_impls(du_t3_core::Dtt::IsDtt)` query (the kernel's
//!   `du_t3::Dtt::IsDtt` re-export resolves to the same trait).
//! - **Phase 2A (`checks::{exhaustiveness, arm_bounds, struct_lits, closed_world, termination}`)**:
//!   structural cross-checks preempting `E0046`, `E0119`, `E0271`/`E0284`,
//!   closing `InferType` & `Gate`, and checking Size-Change Termination.
//! - **Phase 2B (`checks::solver`)**: targeted `InfCx` checks on `ComputeBlock`
//!   `let` bindings (preempting `E0275` overflow), expression scrutinees,
//!   `zstruct` field RHSs, and `zfn` arm return RHSs.
//! - **Phase 3 (`emitter`)**: `DttEmitter` wrapper for remaining userspace
//!   `analysis` diagnostics (concrete `AssertEq`, external calls, `E0603`).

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

#[cfg(feature = "driver")]
mod callbacks;
#[cfg(feature = "driver")]
mod checks;
#[cfg(feature = "driver")]
mod compat;
#[cfg(feature = "driver")]
mod emitter;
#[cfg(feature = "driver")]
mod program;

/// The `rustc -vV` fingerprint this `du-t3-driver` binary was compiled against.
pub const BUILT_RUSTC_VERSION: &str = match option_env!("DU_T3_RUSTC_VERSION") {
    Some(v) => v,
    None => "unknown",
};

/// Execute `du-t3-driver` with the given `rustc`-compatible argument vector.
#[cfg(feature = "driver")]
pub fn run(args: &[String]) -> std::process::ExitCode {
    rustc_driver::catch_with_exit_code(|| {
        let mut cb = callbacks::DttCallbacks;
        rustc_driver::run_compiler(args, &mut cb);
    })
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
