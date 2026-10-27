//! `dtt-macros` — the `dtt!` proc-macro crate (all macros, one crate).
//!
//! A compiler in three phases — `TokenStream ──parse──▶ syntax ──analyze──▶
//! plan ──emit──▶ TokenStream` — plus `convention.rs` (the ABI: every fixed
//! name and module-shape constant) and `diagnostics.rs`. THIN `lib.rs`: no
//! other exports (proc-macro crates cannot export ordinary items).
//!
//! **T6 state: the zfn slice emits.** T3's zstruct, T4's zenum, and T5's
//! decl zfn are joined by the subscription: a `zfn` restates its full
//! telescope inline (the local-macro ruling), references the decl by name
//! → path only, and lowers its `match` body into the witness-in-record
//! emission — the body-minted `M`, the `InputRec` record, ctor-keyed
//! `Arm__{Ctor}` handlers (the kernel hook + the scrutinee domain's elim
//! hook + the decl family with the arm RHS), ctor-keyed TMD impls
//! mirroring the motive GAT values (the recursive ones carrying the p16
//! **cascade bound**), the `Capture`/`CapMotive` **E0046 exhaustiveness
//! witness**, and the `Body`/`Fn`/`Apply` subscription — §8a's wall is
//! dead (the double-projection `Compute` is total by construction).
//! The golden structural test walks `tmp/probe-16/pos.rs`'s Concat. The
//! theorem/proof kinds still report themselves as not yet emitted — one
//! spanned `compile_error!` per node, the constant tag per node kind; an
//! **empty** `dtt! {}` expands to nothing; parse errors yield spanned
//! diagnostics.
//!
//! **T7 state: the theorem statement desugars.** The reasoning layer's
//! grammar is pinned in full — the `by {Theorem}<{args}>` appeal form
//! (minted at parse into the `{Theorem}::Apply<{args}>` call-surface
//! expr), the `Eq::congr!(H: A = B, Z => F<.., Z>: T)` delegation tactic,
//! induction matches, and direct witnesses — and the `A = B` statement
//! sugar DESUGARS at analysis into the kernel Eq's four coordinates
//! (`dtt::Eq::AsTrait<U = dtt::OfTerm<A>, T = <A as dtt::InferType>::Type,
//! X = A, Y = B>` — `plan/statement.rs`), its spanned errors surfacing
//! ahead of the not-yet report. Emission stays deferred to T9: a
//! well-formed theorem still expands to exactly the one spanned not-yet
//! error — the block below isolates it (its only node analyzes clean, so
//! the `compile_error!` is the sole emitted item):
//!
//! ```compile_fail
//! dtt_macros::dtt! {
//!     theorem AppendNil<U: Universe, T: Type<U>, L: List::AsTrait<U = U, T = T>>:
//!         Concat::Apply<U, T, L, List::Nil<U, T>> = L;
//! }
//! ```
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
//! The decl zfn and zfn kinds parse and **emit** (T5/T6 — the ListBinOp
//! golden above); the theorem/proof kinds still report themselves — one
//! spanned `compile_error!` per node, carrying the node's surface span.
//! The emitted modules target the split layout — `crate::List`,
//! `crate::ListBinOp`, `dtt::` — which this doctest harness does not
//! link, so the block below stays red on resolution (the rustc-checked
//! use cases live in `dtt-corpus`):
//!
//! ```compile_fail
//! dtt_macros::dtt! {
//!     decl zfn ListBinOp<
//!         U: Universe, T: Type<U>,
//!         L1: List::AsTrait<U = U, T = T>,
//!         L2: List::AsTrait<U = U, T = T>
//!     >: List::AsTrait<U = U, T = T>;
//!     zfn Concat: ListBinOp<
//!         U: Universe, T: Type<U>,
//!         L1: List::AsTrait<U = U, T = T>,
//!         L2: List::AsTrait<U = U, T = T>
//!     > {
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
//! **[post-split reality — the T4 audit]** The block-level law-5 guard
//! (at most one domain-wide `InferType` promotion blanket per crate; two
//! are E0119 — coherence cannot refute `L: A::AsTrait ∧ L: B::AsTrait`)
//! is **dormant** post-E0210: the crate split orphan-blocks the blanket
//! in the user crate, so every user-crate zenum plans the per-ctor policy
//! and no two plans are ever domain-wide. The guard (and the
//! `DomainBlanket` spelling it pins) is retained with driver-era
//! provenance — it re-arms when a domain is emitted into a crate where
//! `InferType` is local (the kernel's own). The A/B block below is kept
//! as that guard's fixture; it is red here **not** as an E0119 capture
//! (that machine-check lives in probe-07's error artifacts): this doctest
//! harness does not link the split layout (`dtt::`), so the two emitted
//! modules fail resolution.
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
