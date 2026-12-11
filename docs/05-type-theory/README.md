# 05 — Type Theory Translation & Error Maps

If you are coming from **Lean 4**, **Agda**, **Coq / Rocq**, or **Idris 2**, this section translates familiar dependent-type-theory concepts directly into `du-t3`'s Rust trait ABI — and maps every DTT failure mode to both its exact stable `rustc` error code and its `[dtt]` `cargo-du-t3` diagnostic.

---

## Core Mental Model for Type Theorists

- **`Type` (universe)**: Open Rust trait `du_t3::Type: Eval`. Reflected type formers (`Nat::AsType`, `TVec::AsType<T>`) are zero-sized `struct`s implementing `Type`.
- **Typing judgement (`Γ ⊢ e : T`)**: Two distinct forms due to Rust's trait/type split:
  - **Polymorphic checking (`e: TypeCheck<T>`)**: open conversion-based checking (`InferType<Type: IsDefEq<T>>`). Used inside polymorphic containers (`TList<T>`, `TVec<T>`, `TFn<A, B>`).
  - **Sealed point judgement (`e: Dom::AsTrait<...>`)**: closed-world domain membership carrying `formation::Gate + TypeCheck<Dom::AsType<...>> + HasElim + Eval`. Required to pattern-match (`match`) on `e`.
- **Definitional equality (`e₁ ≡ e₂`)**: `e₁: IsDefEq<e₂>` (`Eval<__DttEvalOut = <e₂ as Eval>::__DttEvalOut>`), decided by `rustc`'s trait-solver normalization.
- **No `Prop` / theorem-proving library**: `du-t3` intentionally treats formal theorem proving (`Eq`, `Not`, `Decidable`) as a non-goal (sketches are parked in [`../../IDEAS.md`](../../IDEAS.md)). Impossible GADT branches use `=> !`.

---

## Pages in This Section

1. **[`rosetta-stone.md`](rosetta-stone.md)** — side-by-side Rosetta Stone mapping Lean 4 / Agda / Coq / Idris constructs to `du-t3` surface syntax and emitted Rust traits.
2. **[`rustc-error-map.md`](rustc-error-map.md)** — complete DTT failure-mode ↔ stable `rustc` error-code map backed by all 57 live UI fixtures in `crates/du-t3-corpus/tests/ui/`.
3. **[`driver-diagnostics-map.md`](driver-diagnostics-map.md)** — every `[dtt]` `DiagKind` emitted by `cargo-du-t3`, what raw `rustc` error it preempts, and what automated fixes it offers.
