//! `dtt-macros` — the `dtt!` proc-macro crate.
//!
//! A hand-rolled, `syn`-free compiler lowering surface syntax (`zenum`,
//! `zstruct`, `decl zfn`, `zfn`, `zfn as Sig`) into the uniform
//! `{formation, intro, elim, conv}` Rust trait ABI checked directly by rustc's
//! trait solver.
//!
//! Pipeline: `TokenStream ──parse──▶ syntax ──analyze/emit──▶ TokenStream`,
//! with `convention.rs` pinning the ABI vocabulary and `diagnostics.rs`
//! emitting spanned `compile_error!` items.
//!
//! # Empty invocation
//!
//! An empty `dtt! {}` expands to nothing:
//!
//! ```
//! use dtt_macros::dtt;
//! dtt! {}
//! ```
//!
//! # Smoke example
//!
//! ```
//! #![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
//! use dtt::prelude::*;
//! use dtt_macros::dtt;
//!
//! dtt! {
//!     zenum Nat {
//!         Zero,
//!         Succ<N: Nat::AsTrait>,
//!     }
//!
//!     zfn Double<N: Nat::AsTrait>: Nat::AsTrait {
//!         use Nat::intro::*;
//!         match N as Nat::AsTrait {
//!             Zero => Zero,
//!             Succ<K: Nat::AsTrait> => Succ<Succ<Double::Call<K>>>,
//!         }
//!     }
//! }
//!
//! fn check<L: AssertEq<R>, R>() {}
//! fn main() {
//!     type One = Nat::Succ<Nat::Zero>;
//!     type Two = Nat::Succ<One>;
//!     check::<Double::Call<One>, Two>();
//! }
//! ```
//!
//! # Parse diagnostics
//!
//! Unknown top-level keyword produces a spanned `compile_error!`:
//!
//! ```compile_fail
//! use dtt_macros::dtt;
//! dtt! {
//!     theorem Foo {}
//! }
//! ```
//!
//! Trailing tokens after a `zfn` body are rejected:
//!
//! ```compile_fail
//! use dtt_macros::dtt;
//! dtt! {
//!     zfn Bad<N: Nat::AsTrait>: Nat::AsTrait {
//!         match N as Nat::AsTrait {
//!             Zero => Zero,
//!         }
//!         extra_junk
//!     }
//! }
//! ```
//!
//! A compute block ending in `match` instead of an expression is rejected:
//!
//! ```compile_fail
//! use dtt_macros::dtt;
//! dtt! {
//!     zfn Bad<N: Nat::AsTrait>: Nat::AsTrait {
//!         {
//!             let X: Nat::AsTrait = N;
//!             match X as Nat::AsTrait {
//!                 Zero => Zero,
//!             }
//!         }
//!     }
//! }
//! ```

mod analyze;
mod convention;
mod diagnostics;
mod emit;
mod parse;
mod syntax;

use proc_macro::TokenStream;

/// Lower `dtt!` surface syntax (`zenum`, `zstruct`, `decl zfn`, `zfn`,
/// `zfn as Sig`) into traits and impls checked by rustc's trait solver.
#[proc_macro]
pub fn dtt(input: TokenStream) -> TokenStream {
    let stream: proc_macro2::TokenStream = input.into();
    match parse::parse_items(stream) {
        Ok(items) => emit::expand(&items).into(),
        Err(err) => err.into_compile_error().into(),
    }
}
