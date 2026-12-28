# `du-t3` Ideas & Exploratory Notes

These are design sketches for potential future directions (`v0.2+`) — not committed roadmap items. They record ideas worth keeping around without cluttering the user docs or the current `0.1.x` scope.

---

## 1. `if` / `else if` / `else` Sugar Inside `zfn`

Boolean branching inside a `zfn` currently requires writing an explicit `match Cond as TBool::Value { TBool::True => ..., TBool::False => ... }` (since `TBool::If` is eager in both branches and returns `OfType<T>` rather than a concrete `Dom::Value`).

Standard `if` / `else if` / `else` chains can desugar during parsing directly into nested `match` expressions with zero ABI changes and lazy branch evaluation:

```rust
if TNat::Lt<A, B> {
    A
} else if TNat::EqNat<A, B> {
    TNat::Zero
} else {
    B
}
```

`else` would be required (every `zfn` branch must produce a value), with `TBool` resolved from the caller's scope (or an explicit `if Cond as MyBool::Value` override) so `du-t3-macros` keeps zero dependency on `du-t3::std`.

---

## 2. Well-Founded Recursion (`termination_by <measure>`)

Structural recursion (`match` + course-of-values `below`) covers syntactic sub-term descents with zero proof obligations and transparent compile-time evaluation. Algorithms that decrease along a **non-structural measure** (Euclidean division `Div<N - D, D>`, `Log2<N / 2>`, `Gcd`, lexicographic pairs) cannot be written structurally on the input alone.

Two established options from Lean 4 / Agda:
- **Numeric fuel (`WellFounded.Nat.fix`)**: lower `termination_by <measure : TNat::Value>` to structural recursion on a `Fuel` upper bound initialized to `TNat::Succ<measure>`, threading a `<` descent witness at each call.
- **General accessibility (`Acc<A, R, X>`)**: encode well-foundedness as an inductive accessibility tree in `Type` (no separate `Prop` universe required) and eliminate via `Acc`'s own structural recursor.

---

## 3. Two-Layer Verified Rust (`du-t3` + Aeneas / Verus / Kani)

`du-t3` and imperative Rust verifiers solve complementary halves of the problem:
- **`du-t3`** enforces sealed type-level contracts at Cargo API boundaries inside plain `rustc` (zero external verifier needed by downstream callers), but does **not** verify imperative runtime function bodies (`&mut`, loops, slice indexing).
- **Aeneas / Verus / Kani** verify functional correctness, panic-freedom, and overflow-freedom of small imperative Rust kernels once in a library's CI.

Keeping the two layers separated — small verified plain-Rust kernels wrapped in `#[repr(transparent)]` `du-t3` types whose compile-time bounds discharge the kernels' preconditions — avoids pushing heavy trait cascades through a MIR verifier while giving downstream users zero-cost compile-time guarantees.

---

## 4. Sound Falsity, `noConfusion`, and Unforgeable `Void`

Formal theorem proving (`Eq`, `Not`, `Decidable`) is intentionally out of scope for `du-t3`, and impossible GADT arms currently use `=> !`. If propositional reasoning is ever explored later, constructor disjointness (`Eq<TNat, Zero, Succ<K>> -> Void`) and sound *ex falso quodlibet* (`Void::Absurd<D::AsType, V>`) can be encoded in plain stable `rustc` without an unsound escape hatch:

1. **Disjointness (`noConfusion`)**: combine large elimination (`IsZeroTy: TNat -> Type` mapping `Zero` to `Unit::AsType` and `Succ<K>` to `Void::AsType`) with an indexed `Eq` GADT and `Eq::Subst` transport to produce `OfType<Void::AsType>` from `Eq<TNat, Zero, Succ<K>>`.
2. **Closing `OfType<Void::AsType> => Void::Value`**: attach a `GateToken` associated type on `Type` with an unconditional blanket `impl<T: ?Sized> Inhabits<T> for Void::Token { type Allowed = No; }` so no downstream crate can forge `impl InferType for FakeVoid { type Type = Void::AsType; }` (`E0119` on `Inhabits`, `E0277` on `No: IsYes`, `E0117` orphan rule on `IsYes`).
3. **Eliminating into any sealed domain `D`**: because `D::Value` and `D`'s seal are local to `D`, `du_t3::program!` can emit `impl<V: Void::Value> D::Value for Void::Absurd<D::AsType, V>` whenever a consistent `Void` witness is in scope.
