//! Passing end-to-end integration tests for `du-t3-corpus`, compiled as a
//! separate downstream crate to exercise cross-crate visibility, definitional
//! equality, runtime `zstruct` items, expression scrutinees, abstract
//! parametric checks, inferred `match` types, composable compute-block tails,
//! inline struct literals, unbounded / Rust-trait-bounded parameters,
//! ATB-indexed GADTs (including unbounded indices and cross-crate ATB
//! refinements), explicit `where` clauses, module-attached `impl Dom { ... }`
//! blocks, builtin literal macros, stateful `zenum` constructors, GATs,
//! lifetimes, `#10` Pi types (`decl zfn` / `impl zfn`), Recursor-First
//! `below` / `BRecOn` / `LargeBelow`, nested index shenanigans, and the 37-`let`
//! `MulAddBits` diamond DAG compute block.
//!
//! Uses only the `du-t3` facade (`du_t3::setup!();` + `du_t3::program!`) and
//! carries no crate-level `#![allow(...)]`.

pub mod attachments;
pub mod common;
mod core;
pub mod cross_crate_gadt_atb;
pub mod cross_mod_zstruct_proj;
pub mod defeq_syntax;
pub mod gat_and_stateful_zenum;
pub mod index_shenanigans;
mod indexed;
mod lifetimes;
pub mod mul_add_bits;
pub mod pi_types;
pub mod recursion;
mod surface;
mod surface_sugar;
mod zstruct;
