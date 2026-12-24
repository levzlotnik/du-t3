//! `cargo-du-t3` — the unified CLI, Cargo wrapper, query runner, LSP, and MCP
//! frontend for `du-t3`.
//!
//! Compiles as a minimal stable library when the `driver` feature is disabled,
//! and exposes the full `cli` module and `cargo-du-t3` binary when built with
//! `--features driver`.

#![cfg_attr(feature = "driver", feature(rustc_private))]

#[cfg(feature = "driver")]
pub mod cli;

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
