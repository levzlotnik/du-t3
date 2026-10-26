//! `dtt-macros` — the `dtt!` proc-macro crate (all macros, one crate).
//!
//! A compiler in three phases — `TokenStream ──parse──▶ syntax ──analyze──▶
//! plan ──emit──▶ TokenStream` — plus `convention.rs` (the ABI: every fixed
//! name and module-shape constant) and `diagnostics.rs`. THIN `lib.rs`: no
//! other exports (proc-macro crates cannot export ordinary items).
//!
//! **T4 state: the zstruct and zenum slices emit.** A parsed `zstruct`
//! lowers through `analyze` (the telescope classification + the p10
//! emission laws) into the plan, and `emit` stamps the probe-10 module
//! shape (formation / intro / elim + the mod-root projections; the golden
//! structural test walks `tmp/probe-10/pos.rs`). A parsed `zenum` lowers
//! through `analyze/zenum.rs` (the telescope classification, the
//! recursive-ctor detection, the InferType policy — emission law 5) into
//! the plan, and `emit/zenum.rs` stamps the probe-07 module shape
//! (formation / intro / the promotion blankets / elim + conv with the
//! p13/p15/p16 motive machinery — the golden structural test walks
//! `tmp/probe-07/pos.rs`'s List/Nat). The emitted code targets the
//! foundation crate's prelude (`dtt::Type`, `dtt::InferType`, …) and the
//! user crate's root (`crate::Entity`, `crate::List`) — see
//! `convention.rs`. Every other node kind still reports itself as not yet
//! emitted — one spanned `compile_error!` per node, the constant tag per
//! node kind; an **empty** `dtt! {}` expands to nothing; parse errors
//! yield spanned diagnostics.
//!
//! The zstruct surface (the Schema use case lives in `dtt-corpus`; the
//! golden structural test in `src/golden.rs`):
//!
//! ```text
//! dtt! {
//!     zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L0> {
//!         type Container: Container<V>;
//!         type Generator: Generator<E, V, Self::Container>;
//!         const GENERATOR: Self::Generator;
//!         fn describe() -> String;
//!         type MethodAsGAT<X: XTrait>: RetType<Self::V>;
//!     }
//! }
//! ```
//!
//! The zenum surface (the List/Nat use cases live in `dtt-corpus`; the
//! golden structural tests in `src/golden.rs`):
//!
//! ```text
//! dtt! {
//!     zenum List<U: Universe, T: Type<U>>: Type<U> {
//!         Nil<U, T>,
//!         Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
//!     }
//!     zenum Nat: Type<L1> {
//!         Zero,
//!         Succ<N: Nat::AsTrait>,
//!     }
//! }
//! ```
//!
//! An empty block expands to nothing:
//!
//! ```
//! dtt_macros::dtt! {}
//! ```
//!
//! Every not-yet-emitted node kind parses and then reports itself — one
//! spanned `compile_error!` per node, carrying the node's surface span:
//!
//! ```compile_fail
//! dtt_macros::dtt! {
//!     decl zfn ListBinOp<
//!         U: Universe, T: Type<U>,
//!         L1: List::AsTrait<U = U, T = T>,
//!         L2: List::AsTrait<U = U, T = T>
//!     >: List::AsTrait<U = U, T = T>;
//!     zfn Concat<U: Universe, T: Type<U>,
//!         L1: List::AsTrait<U = U, T = T>,
//!         L2: List::AsTrait<U = U, T = T>
//!     >: List::AsTrait<U = U, T = T> {
//!         match L1 as List::AsTrait<U = U, T = T> {
//!             List::Nil<U, T> => L2,
//!             List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
//!                 List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
//!         }
//!     }
//!     theorem AppendNil<U: Universe, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
//!         Concat::Apply<U, T, L, List::Nil<U, T>> = L;
//!     proof AppendNil {
//!         Eq::Refl<U, T, List::Nil<U, T>>
//!     }
//! }
//! ```
//!
//! The zstruct slice enforces the p10 emission laws at analysis — a GAT
//! bound with a bare `Self` argument (E0277 twice in the hand-validated
//! probe) is rejected with a spanned diagnostic naming the fix:
//!
//! ```compile_fail
//! dtt_macros::dtt! {
//!     zstruct S: Type<L0> {
//!         type M<X: XTrait>: RetType<Self>;
//!     }
//! }
//! ```
//!
//! The zenum slice enforces the emission laws at analysis — the
//! block-level law 5 (two domain-wide `InferType` promotion blankets are
//! E0119; probe-07's Nat deviation, machine-checked):
//!
//! ```compile_fail
//! dtt_macros::dtt! {
//!     zenum A<U: Universe, T: Type<U>>: Type<U> { Nil<U, T> }
//!     zenum B<V: Universe, S: Type<V>>: Type<V> { Nul<V, S> }
//! }
//! ```
//!
//! Parse errors are spanned diagnostics pointing at the offending token:
//!
//! ```compile_fail
//! dtt_macros::dtt! { zenum Bad<T: >: Type<L1> { Zero } }
//! ```
#[proc_macro]
pub fn dtt(input: TokenStream) -> TokenStream {
    expand(TokenStream2::from(input)).into()
}

/// The internal pipeline (unit-testable without rustc): parse → analyze →
/// emit — the BLOCK-level analysis pass carries the block-level emission
/// laws (the zenum slice's law 5: at most one domain-wide `InferType`
/// blanket), a failing node lowers to its spanned `compile_error!` instead
/// (one per node), so a block reports every bad node at once.
pub(crate) fn expand(input: TokenStream2) -> TokenStream2 {
    let mut cursor = parse::Cursor::new(input);
    match parse::parse_dtt_block(&mut cursor) {
        Ok(block) if block.nodes.is_empty() => TokenStream2::new(),
        Ok(block) => analyze::plan_block(&block)
            .into_iter()
            .map(|plan| match plan {
                Ok(plan) => emit::emit_node(&plan),
                Err(err) => diagnostics::to_compile_errors(std::slice::from_ref(&err)),
            })
            .collect(),
        Err(err) => diagnostics::to_compile_errors(std::slice::from_ref(&err)),
    }
}

mod analyze;
mod convention;
mod diagnostics;
mod emit;
#[cfg(test)]
mod golden;
mod parse;
mod plan;
#[cfg(test)]
mod tests;
mod syntax;

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
