//! `cargo-du-t3` — the single unified binary for `du-t3`.
//!
//! Acts as:
//! - Self-dispatching `RUSTC_WORKSPACE_WRAPPER` (passthrough for probes and
//!   non-`du-t3` crates; in-process `rustc_driver` verification pass for `du-t3`
//!   crates with `--cfg du_t3_driver`).
//! - Cargo subcommand (`cargo du-t3 check|test|build|clippy|doc|run`).
//! - Direct CLI query runner (`check --json`, `list-holes`, `inspect-hole`,
//!   `fill-holes`, `list-program`, `list-domain`, `find-by-type`,
//!   `show-definition`, `suggest-arms`, `inspect-goal`, `eval`, `check-eq`,
//!   `cargo-verify`, `init`, `doctor`).
//! - In-process stdio MCP (`mcp`) and LSP (`lsp`) server.

#![feature(rustc_private)]

extern crate rustc_driver;

use std::process::ExitCode;

fn main() -> ExitCode {
    cargo_du_t3::cli::main()
}
