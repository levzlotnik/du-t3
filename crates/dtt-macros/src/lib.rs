//! `dtt-macros` — the `dtt!` proc-macro crate (all macros, one crate).
//!
//! Planned structure (T2, per `full_project.md` §`dtt-macros`): a compiler in
//! three phases — `TokenStream ──parse──▶ syntax ──analyze──▶ plan ──emit──▶
//! TokenStream` — plus `convention.rs` (the ABI: every fixed name and
//! module-shape constant) and `diagnostics.rs`. THIN `lib.rs`: `#[proc_macro]
//! dtt` = parse → analyze → emit; errors → `compile_error!` tokens; no other
//! exports (proc-macro crates cannot export ordinary items).

use proc_macro::TokenStream;

/// The single entry point. Placeholder — T2 will populate this.
#[proc_macro]
pub fn dtt(_input: TokenStream) -> TokenStream {
    panic!("T2 will populate this")
}
