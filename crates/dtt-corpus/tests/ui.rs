//! The trybuild negative suite (T4/T5): every fixture under `tests/ui/` must
//! FAIL to compile with the pinned diagnostic — trybuild asserts rustc's
//! own output against the blessed `.stderr` next to each fixture.
//!
//! The four negatives:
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
//!      Interface impl = one level instantiation; `Lambda<Body>` (the
//!      corpus's U = L0 body) cannot inhabit
//!      `TypeCheck<AsType<L1, TE1>>` — **E0271**, the projection
//!      unification failure (NOT E0277; FINDINGS §7c's neg3 verdict,
//!      tmp/probe-14/err-neg3.txt).
//!
//! The fixtures reference the macro-emitted `List`/`Nat`/`ListBinOp` (the
//! corpus's `dtt!` blocks) and the `dtt` kernel; the `.stderr` files are
//! blessed from this machine's rustc (1.91.x) — trybuild's
//! `TRYBUILD=overwrite` refreshes them.

#[test]
fn ui() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
