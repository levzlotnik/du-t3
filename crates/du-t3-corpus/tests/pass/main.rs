//! Passing end-to-end integration tests for `du-t3-corpus`, compiled as a
//! separate downstream crate to exercise cross-crate visibility, RFC 2451
//! orphan safety (`RevConcat`), definitional equality, runtime `zstruct`
//! items, higher-order application, expression scrutinees, abstract
//! parametric checks, inferred `match` types, composable compute-block tails,
//! inline struct literals, unbounded / Rust-trait-bounded parameters (as
//! compute-block captures included), an ATB-indexed `zenum` with an unbounded
//! index, explicit `where` clauses, module-attached `impl Dom { ... }` blocks
//! (macros, associated `zfn`s with `Self`, pass-through Rust items), the
//! builtin literal macros, pass-through constants with shift operators and
//! brace initializers, matches on indexed GADTs whose fields are bounded by
//! another domain's `AsTrait`, inline struct literals with explicit type
//! arguments, call-bearing `TypeCell = Expr` attachments, and relational
//! `Dtt::ExprKind` checking.
//!
//! Uses only the `du-t3` facade (`du_t3::setup!();` + `du_t3::program!`) and
//! carries no crate-level `#![allow(...)]`.

mod attachments;
pub mod common;
mod core;
pub mod cross_crate_gadt_atb;
pub mod gat_and_stateful_zenum;
mod indexed;
mod lifetimes;
mod surface;
mod zstruct;
