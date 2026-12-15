//! `cargo-du-t3` — the single unified binary for `du-t3`.
//!
//! Acts as:
//! - Self-dispatching `RUSTC_WORKSPACE_WRAPPER` (passthrough for probes and
//!   non-`du-t3` crates; in-process `rustc_driver` verification pass for `du-t3`
//!   crates with `--cfg du_t3_driver`).
//! - Cargo subcommand (`cargo du-t3 check|test|build|clippy|doc|run`).
//! - Direct CLI query runner (`holes`, `fill-hole`, `show-definition`, `list`,
//!   `check --json`, `eval`, `check-eq`, `suggest-arms`, `inspect-goal`,
//!   `init`, `doctor`).
//! - In-process stdio MCP (`mcp`) and LSP (`lsp`) server.

#![feature(rustc_private)]

extern crate rustc_driver;

use std::process::ExitCode;

fn main() -> ExitCode {
    cargo_du_t3::cli::main()
}
