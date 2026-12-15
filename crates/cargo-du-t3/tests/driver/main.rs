//! End-to-end integration tests for the `cargo-du-t3` binary (`RUSTC_WORKSPACE_WRAPPER`,
//! CLI queries, `init`/`doctor`, Phase 2A/2B/3 diagnostics, showcases, and blessed
//! `.stderr` snapshots).

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

mod cli;
mod common;
mod features;
mod phase2;
mod showcases;
mod snapshots;
