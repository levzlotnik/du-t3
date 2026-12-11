# Solver Mechanics & `-Znext-solver`

Making dependent type-level computation work reliably inside `rustc` — under **both** the default trait solver and Rust's next-generation trait solver (`-Znext-solver`) — requires respecting several key trait-solver mechanics.

---

## 1. `ParamEnv` Normalization & Elaborated Supertraits

When `rustc` checks a generic `zfn` or `where` clause, it builds a `ParamEnv` from the item's bounds and elaborates all supertraits:
- `X: Dom::AsTrait<...>` elaborates to `Gate`, `TypeCheck<Dom::AsType<...>>` (`InferType<Type: IsDefEq<Dom::AsType<...>>>`), `HasElim<...>`, and `Eval`.
- `L: IsDefEq<R>` elaborates to `Eval<__DttEvalOut = <R as Eval>::__DttEvalOut>`.
- On an indexed GADT `V: TVec::AsTrait<T, N = TNat::Succ<K>>`, the ATB equality `<V as TVec::HasElim<T>>::N == TNat::Succ<K>` enters the `ParamEnv` directly and is used automatically during normalization.

---

## 2. Avoiding `E0284` Ambiguity & `E0271` Projection Shadowing

Three lowering invariants in `du-t3-macros` prevent classic Rust trait-solver pitfalls:

1. **Named nominal carriers (`Arm{Ctor}`, `LocalCapture`, `Carrier`, `App`)**:
   Every match arm, compute block, struct literal, and function call wraps its captured environment in a distinct nominal `struct` rather than deeply nesting raw associated-type projections. This keeps `rustc`'s type-size and inference-variable work bounded and avoids `E0284` ("type annotations needed") when normalizing nested `match`es.
2. **Explicit ATB binding on indexed `match`es**:
   Matching an indexed GADT requires binding every index on the scrutinee (`match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N>`). This places the index equality squarely in `_match_k::Matcher`'s capture list so `ArmVNil` and `ArmVCons` can refine `N` without projection shadowing or premature `E0275` recursion overflow.
3. **0-generic `decl zfn::{Input, ReturnCheck}`**:
   Keeping `Input` and `ReturnCheck` free of type generics (lifetimes only, carrying type & term parameters as associated types on `Input`) lets `adapters::pi_<hash>::Adapter` unify cleanly with `Sig::Apply` without higher-ranked projection ambiguity (`E0271` / `E0284`).

---

## 3. Preempting Recursive Bound Overflow (`E0275`)

In plain `rustc`, an ill-typed recursive `let` or `match` arm inside a recursive `zfn` can cause the solver to unfold recursive `CanCall` bounds until hitting the recursion limit (`E0275`), masking the real type error.

`du-t3` defends against this at two levels:
- **In emitted code (`du-t3-macros`)**: `let` bindings check their declared bound directly on the local carrier, and impossible arms (`=> !`) omit `Eval`/`ArmCheck` completely, ensuring `bad_let_bound_recursive_preemption.rs` fails cleanly with `E0271`/`E0277` (verified via `EXPECT_ABSENT: E0275` in the UI suite).
- **In `cargo-du-t3` (`du-t3-driver`)**: Phase 2A structural checks and Size-Change Termination run in `after_expansion` *before* `rustc`'s full `analysis` pass, reporting non-terminating cycles, missing arms, or missing ATBs immediately without waiting for solver overflow.

---

## 4. Compatibility with `-Znext-solver`

Rust's next-generation trait solver (`-Znext-solver`) is stricter about projection normalization, alias-relate obligations, and cycle handling than the legacy solver.

Every workspace crate — `du-t3-core`, `du-t3-macros`, `du-t3-builtins`, `du-t3-std`, `du-t3`, `du-t3-corpus` (both passing and all 57 failing UI fixtures), and all 4 flagship `examples/*` — is continuously verified in CI under **both**:
1. Default stable solver (`cargo test --workspace`)
2. Next-generation trait solver (`RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Znext-solver" cargo test --workspace`)

See [`../06-architecture/testing-strategy.md`](../06-architecture/testing-strategy.md) for the full 5-check verification pipeline.
