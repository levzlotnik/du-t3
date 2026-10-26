//! `dtt-macros` — the `dtt!` proc-macro crate (all macros, one crate).
//!
//! A compiler in three phases — `TokenStream ──parse──▶ syntax ──analyze──▶
//! plan ──emit──▶ TokenStream` — plus `convention.rs` (the ABI: every fixed
//! name and module-shape constant) and `diagnostics.rs`. THIN `lib.rs`: no
//! other exports (proc-macro crates cannot export ordinary items).
//!
//! **T5 state: the decl zfn slice emits.** T3's zstruct and T4's zenum are
//! joined by the coord-scheme Pi: a parsed `decl zfn` lowers through
//! `analyze` (the telescope classification — `Universe`/`Type<..>` binders
//! are COORDINATES riding `AsTrait`/`Interface`/`AsType`/`Domain` exactly
//! like `List<U, T>`, the `D::AsTrait<..>`/`TypeCheck<..>` binders are
//! the `Domain` record's term args; the codomain desugars per-site) plus
//! `analyze/level_fold.rs` (the argument parse rules → dedup → the RAW
//! `Max`/`Succ` tree — NEVER normalized by the macro; rustc reduces it
//! via the reflexive `LMax` blanket — and the rides ledger, law 3), and
//! `emit/decl_zfn.rs` stamps the probe-16 ListBinOp module shape: the
//! `Domain` record, the RAW `InU` fold alias, `AsType` +
//! `InferUniv{Univ = InU}`, `Gate`/sealed, `AsTrait` with `{U, T, M}`
//! ATBs and the `Compute` GAT (bound `TypeMotiveDomain<Self::U, Self::T,
//! Self::M>`), the phantom `TypeMotive` + the decl `TypeFamily` + the
//! witnessed `TypeMotiveDomain` (**`+ Sized` — law 19, mandatory**),
//! `Interface`, `Lambda` + its two promotion blankets (**zero
//! where-clauses** — the p14 cap ride is dead under the coord scheme),
//! and the `Apply` alias. The golden structural test walks
//! `tmp/probe-16/pos.rs`'s ListBinOp. Every other node kind still
//! reports itself as not yet emitted — one spanned `compile_error!` per
//! node, the constant tag per node kind; an **empty** `dtt! {}` expands
//! to nothing; parse errors yield spanned diagnostics.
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
//! The decl zfn kind parses and **emits** (T5 — the ListBinOp golden
//! above); the zfn/theorem/proof kinds still report themselves — one
//! spanned `compile_error!` per node, carrying the node's surface span
//! (the block below stays red through those three; the emitted decl zfn
//! module targets the split layout — `crate::List`, `dtt::` — which this
//! doctest harness does not link; the rustc-checked use case lives in
//! `dtt-corpus`):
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
