//! End-to-end integration tests for `du-t3-driver` (Phase 1 `Program`
//! collection, Phase 2A structural passes, Phase 2B targeted solver passes,
//! Phase 3 `DttEmitter`, and `RUSTC_WORKSPACE_WRAPPER` protocol).

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

extern crate rustc_hir;
extern crate rustc_middle;

mod cli;
mod common;
mod features;
mod holes;
mod holes_stress;
mod in_process;
mod phase2;
mod showcases;
mod snapshots;
