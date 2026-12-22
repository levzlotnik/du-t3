//! In-process integration tests for the `du-t3-driver` library crate
//! (`run_collecting`, `run_with_program`, Phase 1 `Program<'tcx>`, typed-hole
//! engine, Phase 2A/2B checks, and `WorkspaceService`).

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

extern crate rustc_hir;
extern crate rustc_middle;

mod checks_regression;
mod common;
mod holes;
mod holes_stress;
mod in_process;
mod mltt_nbe;
