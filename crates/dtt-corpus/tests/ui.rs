//! The trybuild negative suite (T4–T6): every fixture under `tests/ui/`
//! must FAIL to compile with the pinned diagnostic — trybuild asserts
//! rustc's own output against the blessed `.stderr` next to each fixture.
//!
//! The eight negatives:
//!   1. `rogue_impl.rs`   — a downstream `impl List::AsTrait for Rogue`
//!      dies on the unmet sealed supertrait `Gate` (**E0277**, with
//!      rustc's sealed-trait note enumerating the legal impls —
//!      probe-03's closure capture);
//!   2. `seal_path.rs`    — naming the seal path (**E0603** — `sealed`
//!      is private to the domain module; probe-03);
//!   3. `missing_motive_arm.rs` — a `TypeMotive` impl missing its ctor
//!      arms (**E0046** — the rework's "ensure the match is exhaustive",
//!      machine-checked at the motive; p13's verdict / p16's
//!      neg-missing-arm);
//!   4. `pi_monomorphism.rs` — the Pi's universe monomorphism (T5): one
//!      Interface impl = one level instantiation; `Lambda<Body<L0,
//!      TInt>>` (the Concat subscription at U = L0) cannot inhabit
//!      `TypeCheck<AsType<L1, TE1>>` — **E0271**, the projection
//!      unification failure (NOT E0277; FINDINGS §7c's neg3 verdict,
//!      tmp/probe-14/err-neg3.txt);
//!   5. `missing_arm.rs` — a `zfn` with a DELIBERATELY MISSING arm (T6):
//!      the macro mirrors the arms into the scrutinee motive's GATs, so
//!      the emitted `CapMotive` impl is missing its `Cons` → **E0046**
//!      (the exhaustiveness witness — p16's neg-missing-arm on the macro
//!      emission);
//!   6. `rogue_tmd.rs` — a SECOND TMD impl at Concat's Nil-keyed
//!      `InputRec` point with a different `TypeInd` → **E0119** (the
//!      overlap with Concat's ctor-keyed TMD impl — the determinism pin;
//!      p16's neg-rogue-tmd, ported against the emitted ListBinOp);
//!   7. `spelling1.rs` — **law 18's regression fixture** (p16's
//!      spelling1, ported): the per-point eliminator membership as a
//!      trait WHERE-CLAUSE instead of the ATB does not elaborate at the
//!      abstract GAT param → **E0277** at the Interface impl's `Compute`
//!      value;
//!   8. `concat_wrongtooth.rs` — the FLIPPED WITNESSES (p16's
//!      pos-wrongtooth): the corpus teeth's β assertions are non-vacuous
//!      — the flipped witnesses → **E0277** with the fully-normalized
//!      computed values printed.
//!
//! The fixtures reference the macro-emitted `List`/`Nat`/`ListBinOp`/
//! `Concat` (the corpus's `dtt!` blocks) and the `dtt` kernel
//! (`missing_arm.rs` declares its own List + ListBinOp — the emission
//! references `crate::{Domain}`/`crate::{Decl}`, and a fixture is its own
//! crate); the `.stderr` files are blessed from the repo's pinned rustc
//! (1.99.x per `rust-toolchain.toml`; re-blessed 2026-10-26 from the
//! 1.91.1 originals) — trybuild's `TRYBUILD=overwrite` refreshes them.

#[test]
fn ui() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}