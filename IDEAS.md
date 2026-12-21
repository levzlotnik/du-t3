# IDEAS.md

> **Abstract:** This file is intended to accumulate ideas, explorations, and
> type-theoretic sketches for the potential future of `du-t3`. Entries here are
> not committed roadmap items or implemented features; they record validated
> insights and design notes so they are not lost when we decide whether to
> pursue them later.

---

## 1. Sound Falsity, `noConfusion`, and Unforgeable `Void` in Plain Stable `rustc`

**Context:** Plain `rustc` has no built-in notion of contradiction or empty
types that can derive arbitrary consequences in generic trait bounds. Because
`du-t3` intentionally parks theorem proving (`Eq`, `Not`, `Decidable`) for now,
impossible arms currently use `=> !` (leaving `Domain` unimplemented on the arm
witness). If we ever choose to support propositional reasoning and true falsity
in the future, we do **not** need an unsound Haskell-style `undefined` escape
hatch — both `noConfusion` (`Eq<Nat, Zero, Succ<K>> → Void`) and sound *ex falso
quodlibet* into any sealed domain `D` work in plain stable `rustc`.

### 1.1 Deriving `Zero = Succ<K> → Void` via MLTT `noConfusion` (No `impl` for `Void`)

Following Lean 4 / Martin-Löf Type Theory, constructor disjointness does not
require a primitive contradiction rule in the kernel; it follows from three
constructs `du-t3` already supports:

1. **Large elimination (`Nat → Type`):**
   ```rust
   zfn IsZeroTy<N: Nat::AsTrait>: Type {
       match N {
           Zero => Unit::AsType,
           Succ<K> => Void::AsType,
       }
   }
   ```
2. **Propositional equality** as a regular ATB-indexed `zenum`:
   ```rust
   zenum Eq<T: Type>: <A: TypeCheck<T>, B: TypeCheck<T>> -> Type {
       Refl<T, X: TypeCheck<T>> => Eq::AsTrait<T, A = X, B = X>,
   }
   ```
3. **Transport (`Eq::Subst`)** via `Eq::HasElim`: given `P: TFn<T, Type>`,
   `H: Eq<T, A, B>`, and `Pa: TypeCheck<P(A)>`, return `TypeCheck<P(B)>`. On
   the single constructor `Refl<T, X>`, `A = B = X`, so `Pa` already satisfies
   `TypeCheck<P(B)>`.

Applying `Eq::Subst` to `P = IsZeroTy`, `H: Eq<Nat, Zero, Succ<K>>`, and
`Pa = Unit::Tt` (`TypeCheck<Unit::AsType>` = `TypeCheck<IsZeroTy<Zero>>`)
produces a term of `TypeCheck<IsZeroTy<Succ<K>>>` = **`TypeCheck<Void::AsType>`**
while `Void` remains completely uninhabited (zero constructors, zero `impl`s).

### 1.2 Closing `TypeCheck<Void::AsType> ⇒ Void::AsTrait` in Plain Stable `rustc`

Because Rust lacks first-class traits, `Eq::Subst` returns
`TypeCheck<Void::AsType>` rather than a sealed `Void::AsTrait`. Under an open
`InferType` trait, a downstream crate could forge
`impl InferType for FakeVoid { type Type = Void::AsType; }`, preventing a sound
blanket upgrade from `TypeCheck<Void::AsType>` to `Void::AsTrait` without
`du-t3-driver`'s closed-world `InferType` pass.

A 10-line unconditional-blanket mechanism in `du-t3-core` closes this gap
**completely in plain stable `rustc`** (verified across two separate crates on
`rustc 1.99.1` under both the default solver and `-Znext-solver`):

```rust
/// Kernel (`du-t3-core`):
pub struct Yes;
pub struct No;

pub trait IsYes {}
impl IsYes for Yes {}

pub trait Inhabits<Term: ?Sized> {
    type Allowed;
}

pub trait Type {
    type GateToken;
}

/// Elaborated associated type bound: inhabiting `T` requires `T::GateToken`
/// to certify `Allowed: IsYes`.
pub trait InferType {
    type Type: Type<GateToken: Inhabits<Self, Allowed: IsYes>>;
}

pub trait TypeCheck<T: Type>: InferType<Type = T> {}
impl<T: Type, X: InferType<Type = T>> TypeCheck<T> for X {}

/// Kernel `Void`:
pub mod Void {
    use super::{Inhabits, No, Type, TypeCheck};

    pub struct Token(());
    pub struct AsType;
    impl Type for AsType {
        type GateToken = Token;
    }

    /// Unconditional blanket saying `No` for every type `T` in the universe.
    impl<T: ?Sized> Inhabits<T> for Token {
        type Allowed = No;
    }

    /// Sound blanket upgrade: `TypeCheck<Void::AsType>` ==> `Void::AsTrait`.
    pub trait AsTrait: TypeCheck<AsType> {}
    impl<V: TypeCheck<AsType>> AsTrait for V {}
}
```

**Why every cross-crate forgery fails (empirically verified):**

| Downstream attack | Result |
|---|---|
| `impl Inhabits<FakeVoid> for Void::Token { type Allowed = Yes; }` | **`E0119`** (conflicts with the unconditional blanket `impl<T: ?Sized> Inhabits<T> for Void::Token`) |
| `impl InferType for FakeVoid { type Type = Void::AsType; }` | **`E0277`** (`No: IsYes` is not satisfied) |
| `impl IsYes for No {}` | **`E0117`** (orphan rule: both `IsYes` and `No` live in `du-t3-core`) |

Because `InferType` uses an elaborated ATB
(`type Type: Type<GateToken: Inhabits<Self, Allowed: IsYes>>`), any generic
`V: TypeCheck<Void::AsType>` automatically satisfies `V: Void::AsTrait` with
zero extra `where` clauses.

*(Scope boundary: for non-empty domains like `Nat`, a conditional
`impl<T: Nat::Gate> Inhabits<T> for Nat::Token` does not block a downstream
`impl Inhabits<FakeNat> for Nat::Token` because `rustc`'s negative coherence
knows a local `FakeNat` does not implement foreign `Nat::Gate`. That is fine:
non-empty domains already guard on sealed `D::AsTrait` (`D::Gate`), and `Void`
is the one domain whose emptiness permits an unconditional `impl<T: ?Sized>`
blanket.)*

### 1.3 Sound *Ex Falso Quodlibet* Into Any Sealed Domain `D`

With an unforgeable `V: Void::AsTrait` in hand, every `zenum`/`zstruct` `D` can
support sound *ex falso* without introducing an unguarded `Undefined`:

- `du-t3-core` exposes `Void::Absurd<T: Type, V: Void::AsTrait>` (gated by a
  witness `V: Void::AsTrait`).
- Because `D::seal::Sealed`, `D::Gate`, `D::HasElim`, and `D::AsTrait` are all
  **local** to domain `D`'s module, Rust's orphan rules allow `program!` to emit:
  ```rust
  impl<V: Void::AsTrait> D::AsTrait for Void::Absurd<D::AsType, V> { ... }
  ```
- Nobody can construct `Void::Absurd<D::AsType, V>` in a consistent context
  because `Void::AsTrait` has zero inhabitants; it can only be formed inside an
  impossible branch where a `Void` witness was derived (e.g., via `noConfusion`).

---

## 2. Two-Layer Verified Rust: Combining `du-t3` with Aeneas

**Context:** `du-t3` and Aeneas (or Verus / Creusot / Kani) solve orthogonal
halves of verified Rust:

- **`du-t3`** lives inside `rustc`'s own trait solver, enforcing sealed
  dependent type-level contracts at Cargo API boundaries with zero external
  verifier required by downstream callers. It does **not** inspect or verify
  imperative runtime Rust function bodies (`&mut` borrows, loops, slice
  indexing, integer overflow, or functional correctness).
- **Aeneas** translates plain imperative Rust MIR (via Charon) into pure
  functional Lean 4 / Coq / F\* so the library author can prove functional
  correctness, panic-freedom, and overflow-freedom of the runtime body itself.

### 2.1 The Thin-Shell Architecture

Rather than feeding heavy GAT / trait-cascade normalizations into Charon, keep
the two layers cleanly separated:

1. **Inner layer (plain Rust kernels, verified once in CI by Aeneas / Lean 4):**
   Small, MIR-friendly imperative functions operating on slices and `usize`s
   with explicit numeric preconditions.
2. **Outer layer (`du-t3` zero-cost sealed API shell, checked by plain `rustc`):**
   `#[repr(transparent)]` wrappers carrying sealed `du-t3` type indices that
   discharge the inner kernel's preconditions at compile time via `const fn`
   reification, so no downstream caller can violate them or forge a witness.

### 2.2 Concrete Example: Splitting a `DenseTensor` Along Its First Dimension

Splitting a `DenseTensor<TList::Cons<TNat::AsType, D0, Rest>>` across its
leading dimension `D0` into a collection of `D0` sub-tensors of shape `Rest`:

- **`du-t3` proves at the API boundary (for every downstream `cargo check`):**
  - The input tensor has rank at least 1 (`Cons<D0, Rest>` — a rank-0 scalar
    cannot be split).
  - Each output sub-tensor has exact shape `Rest` (`Numel<Rest>` elements), and
    there are `D0` of them (`D0 * Numel<Rest> == Numel<Cons<D0, Rest>>`).
- **Aeneas proves inside the inner runtime kernel (once in the library's CI):**
  - Slicing the flat `f32` buffer at stride `Numel<Rest>` yields exactly `D0`
    non-overlapping sub-buffers with zero remainder, zero panics, no index
    overflow, and exact element-for-element partition of the original buffer.

Together, the two layers eliminate both failure modes: downstream users cannot
call the API with an invalid shape, and the library's own runtime kernel cannot
silently slice at the wrong stride or panic under a valid shape.

---

## 3. Canonical Binary Numerals (`TPos` + `TBin`, and Signed `TInt`)

**Context:** Peano `TNat` is ideal for structural induction and small indexed
containers (`TVec`, `TFin`, protocol credits, bytecode stack depth), but scales
linearly (`O(n)`) and caps literals at 256. Real numeric dimensions (e.g.,
`1024 × 768` tensor shapes, large byte widths, buffer capacities) need
logarithmic `O(log n)` arithmetic without breaking definitional equality.

### 3.1 Why Raw Bitstrings Fail — and the Canonical Coq/Rocq Encoding

Naive bitstrings (`End`, `B0<N>`, `B1<N>`) admit redundant leading zeros
(`End` vs `B0<End>`), breaking definitional equality (`AssertEq` /
`CanCall<..., Out = ...>`).

Instead, adopt Coq/Rocq's canonical `BinNums.positive` + `BinNums.N` encoding
(LSB-first, implicit leading `1` at `One`):

```rust
/// Strictly positive binary integers (1, 2, 3, ...).
/// Value(One) = 1, Value(X0<P>) = 2*P, Value(X1<P>) = 2*P + 1.
zenum TPos {
    One,
    X0<P: TPos::AsTrait>,
    X1<P: TPos::AsTrait>,
}

/// Non-negative binary integers (0, 1, 2, ...).
zenum TBin {
    Zero,
    Pos<P: TPos::AsTrait>,
}
```

- **Unique representation:** every `n ≥ 0` has exactly one type (`0 = Zero`,
  `1 = Pos<One>`, `2 = Pos<X0<One>>`, `6 = Pos<X0<X1<One>>>`, `1024` has depth
  11, `u64::MAX` has depth 64). Two `TBin` terms denote the same number if and
  only if they are syntactically identical types.
- **Canonical signed integers for free:** `zenum TInt { Zero, Pos<P: TPos::AsTrait>, Neg<P: TPos::AsTrait> }`
  (Coq's `BinNums.Z`, with no duplicate `-0`).

### 3.2 Operations, Literals, Reification, and Pretty-Printing

- **SCT-terminating `O(log n)` operations:** `TPos::Succ`, ripple-carry
  `TPos::Add` + `TPos::AddCarry`, shift-and-add `TPos::Mul`, canonical
  `TPos::Pred` / `PredDouble` / `TBin::Sub` (never introducing leading zeros),
  and single-pass `TPos::CmpCont<Acc, A, B>` (`TOrdering`).
- **Literals & reification:** `TBin::lit!(1_024)` in `du-t3-builtins`
  (accepting arbitrary `u128` literals with no 256 cap) + `const fn Reify`
  (`One::VALUE = 1`, `X0<P>::VALUE = P::VALUE * 2`, `X1<P>::VALUE = P::VALUE * 2 + 1`).
- **Driver pretty-printing:** fold `TBin::Pos<X0<X1<One>>>` → `6` in
  `du-t3-driver/src/pretty.rs` alongside Peano folding.
- **Coexistence with `TNat`:** keep `TNat` for structural induction (`TVec`,
  `TFin`, small state/stack counters), use `TBin` for large dimensions and
  arithmetic (with optional `TNat::ToBin` bridging).

### 3.3 Generalizing to Any Base (`Base 10`, `Base 16`, ...)

The same canonical construction generalizes cleanly to any base `B ≥ 2` using a
separate `NonZeroDigit` (`1..B-1`) for the leading digit so leading zeros remain
unrepresentable:

```rust
zenum PosBaseB {
    Lead<D: NonZeroDigit::AsTrait>,
    Step<Low: Digit::AsTrait, High: PosBaseB::AsTrait>,
}

zenum UIntBaseB {
    Zero,
    Pos<P: PosBaseB::AsTrait>,
}
```

- **Avoid `O(B²)` digit-operation tables via `O(B)` symbol ↔ nibble translation:**
  rather than writing 256-arm (hex) or 100-arm (decimal) 2D `AddDigit`/`MulDigit`
  matchers, keep readable nominal digit symbols (`_x0.._xF` or `D0..D9`), map
  each digit to a 4-bit `Nibble` in a flat `O(B)` match (16 or 10 arms), compute
  addition/multiplication on 4-bit nibbles (mod 16 or mod 10 with carry), and
  translate the result back to nominal digit symbols. This keeps `u64` depth at
  16 (hex) or 20 (decimal) with tiny Base-2-sized matchers, and serves as
  strong dogfooding for composed `du-t3` computation domains.
- **`TBin` as the conversion hub (`2K` converters instead of `K²`):**
  - `Base16 ↔ TBin`: direct 4-bit nibble packing/unpacking (zero division).
  - `Base10 → TBin`: Horner's method (`10 * High + Low`).
  - `TBin → Base10`: double-dabble (shift-and-add-3 on BCD nibbles — pure bit
    operations, zero division).

---

## 4. `if` / `else if` / `else` Syntax Sugar in `program!`

**Context:** Boolean branching inside `zfn` bodies currently requires writing an
explicit `match Cond as TBool::AsTrait { TBool::True => ..., TBool::False => ... }`
(or calling `TBool::If::Call<...>` which is eager in both branches and returns
`TypeCheck<T>` rather than a domain's `AsTrait`).

### 4.1 Surface Syntax & Pure Desugaring

Allow standard `if` / `else if` / `else` chains anywhere a `Body` is accepted
(top-level `zfn`, match arms, `let`-block tails, and `zfn as Sig`):

```rust
if TNat::Lt::Call<A, B> {
    A
} else if TNat::EqNat::Call<A, B> {
    TNat::Zero
} else {
    B
}
```

Desugar directly during parsing/lowering into a regular nested `match` (requiring
**zero** new IR nodes, **zero** ABI changes, and preserving lazy branch
evaluation via `_match_k` arms):

```rust
match TNat::Lt::Call<A, B> as TBool::AsTrait {
    TBool::True => A,
    TBool::False => match TNat::EqNat::Call<A, B> as TBool::AsTrait {
        TBool::True => TNat::Zero,
        TBool::False => B,
    },
}
```

- Because each branch lowers to an arm of `_match_k`, only the taken branch is
  evaluated (unlike eager `TBool::If::Call`), and the return type keeps the
  enclosing `zfn`'s full `AsTrait` bound (including ATB indices!).
- **`else` is required** (every `zfn` expression must produce a value); omitting
  `else` produces a spanned `compile_error!`.
- **Dependency hygiene note:** `du-t3-macros` has no hard dependency on
  `du-t3-std`, so either resolve `TBool` through the caller's scope (matching
  `du_t3::setup!()` + `use du_t3::std::*;`), support an explicit
  `if Cond as MyBool::AsTrait { ... }` override, or move `TBool` into
  `du-t3-core` if `if`/`else` becomes a core language construct.

---

## 5. Well-Founded Recursion (`Acc` / `termination_by <measure>`)

**Context:** Structural recursion (`elim::{small, large}` + Lean-exact
`below::BRecOn`) covers every 1-step and k-step syntactic sub-term descent
directly on the scrutinee `x : T`, with zero proof obligations and transparent
definitional reduction (`IsDefEq`). However, algorithms whose recursive calls
decrease along a **non-structural measure** — such as Euclidean division
(`Div<N - D, D>`), `Log2<N / 2>`, `Gcd`, quicksort, or lexicographic
`(M, N)` descents — cannot be expressed via `T::below` alone.

### 5.1 Constructive Encoding via `Acc` (No `Prop` Universe Required)

Following Martin-Löf Type Theory, Agda (`Induction.WellFounded`), and Lean 4
(`Acc` / `WellFounded.fix`), well-founded recursion reduces to **plain
structural recursion on an inductive accessibility tree `Acc`** — and works
entirely in `Type` (no separate `Prop` universe is required for soundness;
Lean only places `Acc` in `Prop` for runtime erasure and proof irrelevance):

- **Accessibility tree `Acc<A, R, X>`:** an indexed inductive family with a
  single constructor `Intro`: `X` is accessible under relation `R : A → A → Type`
  iff every `Y` with a descent witness `R<Y, X>` is already accessible
  (`(Y: A) → R<Y, X> → Acc<A, R, Y>`). Because `Acc` is inductive, every
  `Acc<A, R, X>` witness has finite depth — encoding the absence of infinite
  descending chains `x₀ ≻ x₁ ≻ x₂ ≻ …`.
- **Well-foundedness `WellFounded<A, R>`:** `(X: A) → Acc<A, R, X>`.
- **Fixpoint `WfFix`:** eliminates `Acc<A, R, X>` via `Acc`'s own structural
  recursor (`Acc::elim`). Inside the step function `F(x, rec)`, calling
  `rec(y, proof : R<y, x>)` steps into the strictly smaller sub-tree
  `h(y, proof) : Acc<A, R, y>`, so `rustc` enforces termination at definition
  time via the same recursor-first mechanism as `below`.

### 5.2 Practical `TNat`-Measure Fast Path (Lean 4's `WellFounded.Nat.fix`)

For numeric measures (`termination_by <expr : TNat::Value>`), Lean 4 avoids
general `Acc` proof trees in favor of `WellFounded.Nat.fix`: recursing
structurally on a `TNat` fuel upper bound `TNat::Succ<Measure<Args...>>`.
In `du-t3`, that gives a lighter-weight path with transparent NbE reduction:

- Lower `termination_by <measure>` to a helper recursing structurally on
  `Fuel: TNat::Value` via `TNat::elim` (initialized to `TNat::Succ<measure>`),
  passing a descent witness `Lt<Measure<RecArgs>, Fuel>` at each recursive call
  (or eliminating the impossible `Fuel = Zero` case once Section 1's
  `noConfusion` / `Void::Absurd` is available).

### 5.3 Prerequisites & Scope Boundary

- **General `Acc` / `WfFix`:** requires first-class dependent Pi types
  (higher-order `rec` callback `(Y: A) → R<Y, X> → Motive<Y>` and Pi-valued
  motives) plus indexed relation witnesses (`TNat::Lt`, `Eq`, lexicographic
  products), naturally pairing with Section 1's propositional reasoning in
  `v0.2+`.
- **Interaction with `below`:** keep `elim` + `below::BRecOn` as the default
  path for structural recursion (`termination_by structural x` in Lean terms),
  and reserve `termination_by <measure>` for genuinely non-structural descents
  so everyday functions stay proof-free and definitionally transparent.





