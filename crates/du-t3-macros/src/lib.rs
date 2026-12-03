//! `du-t3-macros` — the proc-macro crate behind `du_t3::program!`.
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
//! Every emitted top-level module carries
//! `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]`, so
//! `program!` blocks compile warning-free without any crate-level
//! `#![allow(...)]`. Emitted code resolves the kernel judgement traits
//! (`Type`, `InferType`, `TypeCheck`, `Dtt`, ...) through the enclosing scope,
//! so callers keep `du_t3::setup!();` (or `use du_t3::prelude::*;`) in scope.
//!
//! # Empty invocation
//!
//! An empty `program! {}` expands to nothing:
//!
//! ```
//! du_t3_macros::program! {}
//! ```
//!
//! # Smoke example
//!
//! ```
//! use du_t3::prelude::*;
//! use du_t3_macros::program;
//!
//! program! {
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
//! du_t3_macros::program! {
//!     theorem Foo {}
//! }
//! ```
//!
//! Trailing tokens after a `zfn` body are rejected:
//!
//! ```compile_fail
//! du_t3_macros::program! {
//!     zfn Bad<N: Nat::AsTrait>: Nat::AsTrait {
//!         match N as Nat::AsTrait {
//!             Zero => Zero,
//!         }
//!         extra_junk
//!     }
//! }
//! ```
//!
//! Compute blocks compose: `{ let ...; match ... }` lowers onto the block's
//! `ComputeBlock`, and the tail `match` may infer its scrutinee type from the
//! `let`-bound variable:
//!
//! ```
//! use du_t3::prelude::*;
//! use du_t3_macros::program;
//!
//! program! {
//!     zenum Mode {
//!         Fast,
//!         Safe,
//!     }
//!
//!     zfn Flip<M: Mode::AsTrait>: Mode::AsTrait {
//!         use Mode::intro::*;
//!         match M as Mode::AsTrait {
//!             Fast => Safe,
//!             Safe => Fast,
//!         }
//!     }
//!
//!     zfn FlipTwice<M: Mode::AsTrait>: Mode::AsTrait {
//!         {
//!             let Once: Mode::AsTrait = Flip::Call<M>;
//!             match Once {
//!                 Mode::Fast => Mode::Safe,
//!                 Mode::Safe => Mode::Fast,
//!             }
//!         }
//!     }
//! }
//!
//! fn assert_defeq<L: AssertEq<R>, R>() {}
//! fn main() {
//!     assert_defeq::<FlipTwice::Call<Mode::Fast>, Mode::Fast>();
//! }
//! ```
//!
//! A `match` on a compound expression must name its scrutinee type; omitting
//! `as Dom::AsTrait<...>` is a spanned error:
//!
//! ```compile_fail
//! use du_t3::prelude::*;
//! use du_t3_macros::program;
//!
//! program! {
//!     zenum Mode {
//!         Fast,
//!         Safe,
//!     }
//!
//!     zfn Bad<M: Mode::AsTrait>: Mode::AsTrait {
//!         use Mode::intro::*;
//!         match Mode::Safe {
//!             Fast => Safe,
//!             Safe => Fast,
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

/// Lower `du_t3::program!` surface syntax (`zenum`, `zstruct`, `decl zfn`,
/// `zfn`, `zfn as Sig`) into traits and impls checked by rustc's trait solver.
#[proc_macro]
pub fn program(input: TokenStream) -> TokenStream {
    let stream: proc_macro2::TokenStream = input.into();
    match parse::parse_items(stream) {
        Ok(items) => emit::expand(&items).into(),
        Err(err) => err.into_compile_error().into(),
    }
}
