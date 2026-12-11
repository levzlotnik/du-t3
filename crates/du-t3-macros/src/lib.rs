//! `du-t3-macros` — the proc-macro crate behind `du_t3::program!`.
//!
//! A hand-rolled, `syn`-free compiler lowering surface syntax (`zenum`,
//! `zstruct`, `decl zfn`, `zfn`, ad-hoc `impl ... as Sig` attachments, and
//! module-attached `impl Dom { ... }` blocks) into the uniform
//! `{formation, intro, elim, conv}` Rust trait ABI checked directly by rustc's
//! trait solver.
//!
//! Pipeline: `TokenStream ──parse──▶ syntax ──lower──▶ ir ──emit──▶ TokenStream`,
//! with `convention.rs` pinning the ABI vocabulary and `diagnostics.rs`
//! emitting spanned `compile_error!` items.
//!
//! Every emitted top-level module carries
//! `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]`, so
//! `program!` blocks compile warning-free without any crate-level
//! `#![allow(...)]`. Emitted code resolves the kernel judgement traits
//! (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`, `Dtt`, ...)
//! through the enclosing scope, so callers keep `du_t3::setup!();` (or
//! `use du_t3::prelude::*;`) in scope.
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
//! fn check<L: IsDefEq<R>, R: Eval>() {}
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
//! fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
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
//!
//! # Module-attached `impl Dom { ... }`
//!
//! An `impl Dom { ... }` block merges into the `zenum` or `zstruct` of the
//! same name declared in the same `program!` block. It holds `[pub]
//! macro_rules!` macros, associated `zfn`s (where `Self` is the receiver, an
//! ordinary parameter `__Self: Dom::AsTrait<...>` after lowering), and ordinary
//! Rust items that pass straight into the domain's module:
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
//!     decl zfn NatOp<N: Nat::AsTrait>: Nat::AsTrait;
//!
//!     impl Nat {
//!         /// A literal macro, re-exported as `Nat::lit!`.
//!         pub macro_rules! lit {
//!             ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
//!         }
//!
//!         /// Addition with the receiver as the left operand.
//!         zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
//!             use Nat::intro::*;
//!             match Self {
//!                 Zero => M,
//!                 Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
//!             }
//!         }
//!
//!         /// An associated `zfn` can be attached to any `decl zfn`.
//!         zfn Twice<Self>: Nat::AsTrait {
//!             Nat::Add::Call<Self, Self>
//!         }
//!
//!         /// An ordinary Rust item, passed through verbatim.
//!         pub const NAME: &'static str = "Nat";
//!     }
//!
//!     impl<N: Nat::AsTrait> Nat::Twice<N> as NatOp(N);
//! }
//!
//! fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
//!
//! fn main() {
//!     type Two = Nat::lit!(2);
//!     type Four = Nat::lit!(4);
//!     assert_defeq::<Nat::Add::Call<Two, Two>, Four>();
//!     assert_defeq::<NatOp::Call<NatOp::Lambda<Nat::Twice::AsTerm>, Two>, Four>();
//!     assert_eq!(Nat::NAME, "Nat");
//! }
//! ```
//!
//! A `zstruct` takes attached items the same way, and `impl`-level
//! parameters are prepended to each associated `zfn`:
//!
//! ```
//! use du_t3::prelude::*;
//! use du_t3_macros::program;
//!
//! program! {
//!     zenum Bool {
//!         Tt,
//!         Ff,
//!     }
//!
//!     zstruct Pair<A: Type, B: Type> {
//!         type Fst: TypeCheck<A>;
//!         type Snd: TypeCheck<B>;
//!     }
//!
//!     zfn MkPair<U: Unit::AsTrait>: Pair::AsTrait<Bool::AsType, Unit::AsType> {
//!         Pair::AsTrait<Bool::AsType, Unit::AsType> {
//!             type Fst = Bool::Tt;
//!             type Snd = Unit::Tt;
//!         }
//!     }
//!
//!     impl<A: Type, B: Type> Pair<A, B> {
//!         /// Swap the components of the receiver.
//!         zfn Swap<Self>: Pair::AsTrait<B, A> {
//!             Pair::AsTrait<B, A> {
//!                 type Fst = Self::Snd;
//!                 type Snd = Self::Fst;
//!             }
//!         }
//!     }
//! }
//!
//! fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
//!
//! fn main() {
//!     type Swapped = Pair::Swap::Call<Bool::AsType, Unit::AsType, MkPair::Call<Unit::Tt>>;
//!     assert_defeq::<Pair::Fst<Unit::AsType, Bool::AsType, Swapped>, Unit::Tt>();
//!     assert_defeq::<Pair::Snd<Unit::AsType, Bool::AsType, Swapped>, Bool::Tt>();
//! }
//! ```
//!
//! The target of an `impl` block must be a `zenum` or `zstruct` declared in
//! the same `program!` block:
//!
//! ```compile_fail
//! du_t3_macros::program! {
//!     impl Missing {
//!         pub const NAME: &'static str = "Missing";
//!     }
//! }
//! ```
//!
//! An associated `zfn` parameter must not redeclare an `impl` parameter,
//! which is already in scope:
//!
//! ```compile_fail
//! use du_t3::prelude::*;
//! use du_t3_macros::program;
//!
//! program! {
//!     zenum Wrap<T: Type> {
//!         Pure<T>,
//!     }
//!
//!     impl<T: Type> Wrap<T> {
//!         zfn Identity<T: Type, Self>: Wrap::AsTrait<T> {
//!             Self
//!         }
//!     }
//! }
//! ```
//!
//! The `Self` receiver does not exist outside an `impl Dom` block:
//!
//! ```compile_fail
//! use du_t3::prelude::*;
//! use du_t3_macros::program;
//!
//! program! {
//!     zenum Nat {
//!         Zero,
//!         Succ<N: Nat::AsTrait>,
//!     }
//!
//!     zfn Identity<Self>: Nat::AsTrait {
//!         Self
//!     }
//! }
//! ```
//!
//! # Pass-Through Rust Items
//!
//! An ordinary Rust item inside `impl Dom { ... }` is collected intact. A
//! `const`, `static`, or `type` item ends at its `;`, so a brace initializer
//! is not mistaken for a body, and the `<` of a shift or comparison operator
//! never opens an angle-bracket level that would hide that `;`:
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
//!     impl Nat {
//!         pub const MASK: u32 = 1 << 4;
//!         pub const SHIFTED: u32 = (1u32 << (2 + 1)) | 0b0001_0000;
//!         pub const BLOCK: u32 = { 1 };
//!         pub const BLOCKED_MASK: u32 = { MASK } << 1;
//!         pub const COMPARE: bool = MASK < 33;
//!         pub const SIZES: usize = core::mem::size_of::<Vec<(u8, u16)>>();
//!         pub type Name = &'static str;
//!         pub type PairOf<A, B> = (A, B);
//!         pub const NAME: Name = "Nat";
//!         pub const PAIR: PairOf<u8, bool> = (1, true);
//!         pub fn pair_of_two() -> PairOf<u8, u8> {
//!             (2, 2)
//!         }
//!         pub trait ToUsize {
//!             fn to_usize() -> usize;
//!         }
//!     }
//! }
//!
//! fn main() {
//!     assert_eq!(Nat::MASK, 16);
//!     assert_eq!(Nat::SHIFTED, 24);
//!     assert_eq!(Nat::BLOCK, 1);
//!     assert_eq!(Nat::BLOCKED_MASK, 32);
//!     assert!(Nat::COMPARE);
//!     assert!(Nat::SIZES > 0);
//!     assert_eq!(Nat::NAME, "Nat");
//!     assert_eq!(Nat::PAIR, (1, true));
//!     assert_eq!(Nat::pair_of_two(), (2, 2));
//! }
//! ```

mod analyze;
mod convention;
mod diagnostics;
mod emit;
mod ir;
mod lower;
mod parse;
mod syntax;
mod tokens;

use proc_macro::TokenStream;

/// Lower `du_t3::program!` surface syntax (`zenum`, `zstruct`, `decl zfn`,
/// `zfn`, ad-hoc `impl ... as Sig` attachments, and `impl Dom { ... }` blocks)
/// into traits and impls checked by rustc's trait solver.
#[proc_macro]
pub fn program(input: TokenStream) -> TokenStream {
    let stream: proc_macro2::TokenStream = input.into();
    match parse::parse_items(stream) {
        Ok(items) => emit::expand(&items).into(),
        Err(err) => err.into_compile_error().into(),
    }
}
