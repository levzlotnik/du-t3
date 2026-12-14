# Inductive Types, GADTs & Stateful `zenum`

A **`zenum`** declares a closed inductive type — ranging from simple enums and recursive ADTs to **ATB-indexed GADTs** and **stateful runtime inductive structures** whose constructors carry real Rust fields alongside compile-time indices.

---

## 1. Plain & Parameterized `zenum`

```rust,compiles
du_t3::setup!();

du_t3::program! {
    /// Simple enumeration.
    zenum Mode {
        Fast,
        Safe,
    }

    /// Recursive inductive type.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    /// Parameterized by a DTT `Type`.
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
    }

    /// Parameterized by an ordinary Rust type (bounds are optional).
    zenum Tagged<K: core::fmt::Debug> {
        Unit<K>,
        Wrap<K, Inner: Tagged::AsTrait<K>>,
    }
}
```

### What `zenum Dom<Params...>` Exports

Inside `pub mod Dom`, `du_t3::program!` emits:
- **`Dom::AsType<Params...>`** — the reflected type former (`impl Type`).
- **`Dom::AsTrait<Params...>`** — the sealed point judgement (`Dtt::AsTrait + formation::Gate + TypeCheck<AsType<...>> + HasElim<...> + Eval`).
- **`Dom::Ctor<...>`** (also under `Dom::intro::Ctor`) — every constructor as a `struct` implementing `Dom::AsTrait<...>`.
- **`Dom::Motive`, `Dom::Matcher`, `Dom::HasElim`** (under `Dom::elim`) — the structural eliminator lowered automatically by `match`.

---

## 2. Indexed Families (GADTs) via Associated Type Bounds

To declare indices that vary by constructor, add `: <Indices...> -> Type` after the uniform parameters and annotate each constructor with `=> Dom::AsTrait<Params..., Idx = Expr, ...>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Length-indexed vectors: uniform element type `T`, varying length index `N`.
    zenum Vec<T: Type>: <N: TNat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = TNat::Zero>,
        VCons<
            T,
            K: TNat::AsTrait,
            Head: TypeCheck<T>,
            Tail: Vec::AsTrait<T, N = K>,
        > => Vec::AsTrait<T, N = TNat::Succ<K>>,
    }

    /// Bounded natural numbers strictly below `N` (`0 <= i < N`).
    zenum Fin: <N: TNat::AsTrait> -> Type {
        FZero<K: TNat::AsTrait> => Fin::AsTrait<N = TNat::Succ<K>>,
        FSucc<K: TNat::AsTrait, Prev: Fin::AsTrait<N = K>> => Fin::AsTrait<N = TNat::Succ<K>>,
    }
}
```

Every index declared in `: <Indices...> -> Type` becomes an associated type on `Dom::HasElim` (and therefore on `Dom::AsTrait`), so callers can:
- Constrain an index at a signature boundary: `V: Vec::AsTrait<T, N = TNat::Succ<K>>`.
- Project an index from an abstract value: `V::N`.
- Declare multi-index GADTs, such as `Coord: <N: TNat::AsTrait, Shape: TVec::AsTrait<Size::AsType, N = N>> -> Type` in `examples/tensor`.

---

## 3. Stateful `zenum` Constructors (Runtime Fields + Compile-Time Indices)

Any `zenum` constructor — plain, parameterized, or indexed GADT — may carry **named runtime fields** inside `{ field: Ty, ... }`:

```rust,compiles
du_t3::program! {
    /// A runtime table row whose GADT index is the exact schema `S` it belongs to.
    zenum Row: <S: TVec::AsTrait<ColSpec::AsType>> -> Type {
        /// The empty row of the empty schema (stays a ZST unit struct).
        Empty => Row::AsTrait<S = TVec::VNil<ColSpec::AsType>>,

        /// A head cell followed by the rest of the row.
        Cons<
            Head: ColSpec::AsTrait,
            Tail: TVec::AsTrait<ColSpec::AsType>,
            Rest: Row::AsTrait<S = Tail>,
        > {
            value: CellOf<Head>,
            rest: Rest,
        } => Row::AsTrait<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }
}
```

For every stateful constructor `{ field: Ty, ... }`, `du_t3::program!` emits:
- A named-field `pub struct` with each declared field `pub` plus a private `_dtt_phantom: PhantomData<...>` marker.
- A plain **`pub fn new(value: CellOf<Head>, rest: Rest) -> Self`** constructor so runtime callers never touch `_dtt_phantom`:

```rust,compiles
let row = Row::Cons::new(
    1_i64,
    Row::Cons::new(None, Row::Cons::new(String::from("ada"), Row::Cons::new(true, Row::Empty))),
);
```

Constructors without `{ ... }` remain zero-sized unit or tuple structs (`Row::Empty`). This pattern powers both `Row` and `Columns` in [`examples/registry`](../03-patterns-and-examples/example-registry.md).

---

## 4. Pattern Matching (`match`)

`match` eliminates any expression whose type is a `zenum` (or `zstruct`) `AsTrait`:

### Inferred vs. Explicit Scrutinee Types

When matching a bare in-scope variable whose ambient bound is already a non-indexed `Dom::AsTrait<...>`, `as Dom::AsTrait<...>` is optional:

```rust,compiles
zfn Flip<M: Mode::AsTrait>: Mode::AsTrait {
    match M {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

For compound expression scrutinees (function calls, projections, constructor applications) or **indexed GADTs** where you must bind the scrutinee's index explicitly, write `match <expr> as Dom::AsTrait<...>`:

```rust,compiles
zfn IsEmpty<T: Type, V: TVec::AsTrait<T>>: TBool::AsTrait {
    use TVec::intro::*;
    match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
        VNil<T> => TBool::True,
        VCons<T, K: TNat::AsTrait, H: TypeCheck<T>, Tail: TVec::AsTrait<T, N = K>> => TBool::False,
    }
}
```

> **Indexed GADT rule:** Always bind every index ATB on an indexed `match` (`N: TNat::AsTrait = V::N` or `N: TNat::AsTrait = TNat::Succ<K>`). Both `rustc` and `cargo-du-t3` (`missing_atb`) enforce this so constructor index refinements stay sound.

### Exhaustiveness, Determinism & Impossible Arms (`=> !`)

- **Exhaustiveness**: Every constructor of `Dom` must appear as an arm. Missing a constructor fails in `rustc` (`E0046`) and produces a paste-ready arm snippet in `cargo-du-t3` (`missing_match_arm`).
- **Determinism**: Repeating a constructor fails in `rustc` (`E0119`) and `cargo-du-t3` (`duplicate_match_arm`).
- **Impossible arms (`=> !`)**: When a scrutinee's index rules out a constructor (for instance `VNil` when `N = TNat::Succ<K>`), mark that arm `=> !`:

```rust,compiles
zfn FocusStep<
    K: TNat::AsTrait,
    Prev: TFin::AsTrait<N = K>,
    S: TVec::AsTrait<ColSpec::AsType, N = TNat::Succ<K>>,
>: ColLens::AsTrait<S> {
    use du_t3::std::TVec::intro::*;
    match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
        VNil<ColSpec::AsType> => !,
        VCons<
            ColSpec::AsType,
            Head: ColSpec::AsTrait,
            Tail: TVec::AsTrait<ColSpec::AsType, N = K>,
        > => ColLens::Data<
            TVec::VCons<ColSpec::AsType, Head, Tail>,
            TailLens<Head, Tail, Focus::Call<Tail, Prev>>,
        >,
    }
}
```

Notice two powerful things happening in that arm (taken straight from `examples/registry/src/lens.rs`):
1. **Cross-crate GADT arm-field ATB refinement**: Even though `TVec` comes from `du_t3::std`, the `VCons` arm can refine `Tail: TVec::AsTrait<ColSpec::AsType, N = K>` against the ambient capture `K`, allowing `Focus::Call<Tail, Prev>` to typecheck directly with `Prev: TFin::AsTrait<N = K>`.
2. **Compound arm-field narrowing**: Arm fields can also add extra Rust trait or lifetime bounds alongside the narrowed domain bound — for example `Head: ColSpec::AsTrait + 'static` (used in `FocusHead` in `examples/registry/src/lens.rs`).

### Importing Constructors Inside a `zfn`

Place `use Dom::intro::*;` at the top of a `zfn` body (before the body expression or `match`) to spell constructors unqualified in both patterns and expressions.

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Forgetting a Constructor Arm

```rust,does_not_compile
zfn BadVec<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
    use TVec::intro::*;
    match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
        VCons<T, K: TNat::AsTrait, Head: TypeCheck<T>, Tail: TVec::AsTrait<T, N = K>> => TNat::Zero,
    }
}
```

`cargo du-t3 check` reports the missing arm with a paste-ready skeleton (plain `rustc` rejects it with `E0046: missing: VNil`):

```text
error: [dtt] non-exhaustive match on `TVec` in `BadVec`: missing `VNil`
  --> src/lib.rs:10:9
   |
10 |     zfn BadVec<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
   |         ^^^^^^
   |
   = help: add the missing arm(s):
               VNil<T> => ...
```

### Mistake 2 — Omitting the ATB Index Binding on an Indexed GADT

```rust,driver_error
zfn MissingIndexAtb<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
    use TVec::intro::*;
    match V as TVec::AsTrait<T> {
        VNil<T> => TNat::Zero,
        VCons<T, K: TNat::AsTrait, Head: TypeCheck<T>, Tail: TVec::AsTrait<T, N = K>> => TNat::Succ<K>,
    }
}
```

`cargo du-t3 check` catches this before `rustc` ever reaches solver errors:

```text
error: [dtt] match on indexed domain `TVec` in `MissingIndexAtb` must explicitly bind index `N` via `N = ...`
 --> src/lib.rs:6:9
  |
6 |     zfn MissingIndexAtb<T: Type, V: TVec::AsTrait<T>>: TNat::AsTrait {
  |         ^^^^^^^^^^^^^^^
  |
  = help: write `TVec::AsTrait<..., N = ...>` in the `match ... as ...` scrutinee type
```

**Fix**: write `match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> { ... }`.

### Mistake 3 — Calling a Non-Empty Function on `VNil`

```rust,does_not_compile
type Bad = TVec::Head::Call<TNat::AsType, TNat::Zero, TVec::VNil<TNat::AsType>>;
```

Plain `rustc` rejects the call with **`E0271`** (`type mismatch resolving <VNil<...> as HasElim<...>>::N == Succ<Zero>` — expected `Succ<Zero>`, found `Zero`).

### Mistake 4 — Omitting `as Dom::AsTrait` on a Compound Scrutinee

```rust,does_not_compile
zfn Bad<M: Mode::AsTrait>: Mode::AsTrait {
    match Mode::Safe {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

`du_t3::program!` rejects this during macro expansion:

```text
error: du_t3::program!: `match` on a compound expression requires an explicit scrutinee type; write `match <expr> as Dom::AsTrait<...>`
```

**Fix**: write `match Mode::Safe as Mode::AsTrait { ... }`, or match directly on the bare variable `match M { ... }`.
