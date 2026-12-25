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
        Succ<N: Nat::Value>,
    }

    /// Parameterized by a DTT `Type`.
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: OfType<T>, Tail: List::Value<T>>,
    }

    /// Parameterized by an ordinary Rust type (bounds are optional).
    zenum Tagged<K: core::fmt::Debug> {
        Plain<K>,
        Wrap<K, Inner: Tagged::Value<K>>,
    }
}
```

### What `zenum Dom<Params...>` Exports

Inside `pub mod Dom`, `du_t3::program!` emits:
- **`Dom::AsType<Params...>`** — the reflected type former (`impl Type`).
- **`Dom::Term<Params...>`** — the lazy syntactic term judgement: `Intro + InferType<Type: IsDefEq<AsType<...>>>`, zero evaluation (internal).
- **`Dom::Expr<Params...>`** — the normalizable expression judgement (`Term + HasEval<__NF: Dom::Value<...>>`, satisfied by `zfn` calls and `Dom::Value`s; handled automatically inside `du_t3::program!`).
- **`Dom::Value<Params...>`** — the sealed, evaluated normal-form judgement you write in user code (`Elim + HasEval<__NF = Self> + Gate`, mono-safe, implemented by the domain's constructors).
- **`Dom::Ctor<...>`** (also under `Dom::intro::Ctor`) — every constructor as a `struct` implementing the full `Term` / `Expr` / `Value` stack, plus no-op `Ctor__CanCall` markers and `Ctor__Lambda` tokens.
- **`Dom::elim::{small, large}::{Motive, Matcher, Elim}`** (also re-exported as `Dom::{Motive, Matcher, Elim}`) — the structural eliminators lowered automatically by `match`: `small` for value-indexed domains, `large` for type-indexed domains (`MatchKind::Large`).
- **`Dom::below`** (recursive domains only) — the Lean 4 `Nat.below`-style course-of-values recursion module (`BRecOn`, `BRecMatcher`, `BRecStep`, `BelowLookup`) that powers `RecStrategy::BelowBRec` (see [Recursion Patterns & Termination Lowering](recursion-and-termination.md)).

---

## 2. Indexed Families (GADTs) via Associated Type Bounds

To declare indices that vary by constructor, add `: <Indices...> -> Type` after the uniform parameters and annotate each constructor with `=> Dom::Value<Params..., Idx = Expr, ...>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Length-indexed vectors: uniform element type `T`, varying length index `N`.
    zenum Vec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => Vec::Value<T, N = TNat::Zero>,
        VCons<T, K: TNat::Value, Head: OfType<T>, Tail: Vec::Value<T, N = K>>
            => Vec::Value<T, N = TNat::Succ<K>>,
    }

    /// Bounded natural numbers strictly below `N` (`0 <= i < N`).
    zenum Fin: <N: TNat::Value> -> Type {
        FZero<K: TNat::Value> => Fin::Value<N = TNat::Succ<K>>,
        FSucc<K: TNat::Value, Prev: Fin::Value<N = K>> => Fin::Value<N = TNat::Succ<K>>,
    }
}
```

Every index declared in `: <Indices...> -> Type` becomes an associated type on `Dom::Intro` (and therefore on `Dom::Term` / `Dom::Value`), so callers can:
- Constrain an index at a signature boundary: `V: Vec::Value<T, N = TNat::Succ<K>>`.
- Project an index from an abstract value: `V::N`.
- Declare multi-index GADTs, such as `Coord: <N: TNat::Value, Shape: TVec::Value<Size::AsType, N = N>> -> Type` in `examples/tensor`.

---

## 3. Stateful `zenum` Constructors (Runtime Fields + Compile-Time Indices)

Any `zenum` constructor — plain, parameterized, or indexed GADT — may carry **named runtime fields** inside `{ field: Ty, ... }`:

```rust,compiles
du_t3::program! {
    /// A runtime table row whose GADT index is the exact schema `S` it belongs to.
    zenum Row: <S: TVec::Value<ColSpec::AsType>> -> Type {
        /// The empty row of the empty schema (stays a ZST unit struct).
        Empty => Row::Value<S = TVec::VNil<ColSpec::AsType>>,

        /// A head cell followed by the rest of the row.
        Cons<
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType>,
            Rest: Row::Value<S = Tail>,
        > {
            value: CellOf<Head>,
            rest: Rest,
        } => Row::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }
}
```

For every stateful constructor `{ field: Ty, ... }`, `du_t3::program!` emits:
- A named-field `pub struct` with each declared field `pub` plus a private `_dtt_phantom: PhantomData<...>` marker.
- A plain **`pub fn new(value: CellOf<Head>, rest: Rest) -> Self`** constructor so runtime callers never touch `_dtt_phantom`.

Because the constructor's GADT index `S` is computed from the `Head`/`Tail` parameters (not inferable from the cell values alone), row construction is anchored by the expected row type — exactly what `examples/registry` does with its `row![]` builder macro and `TableRegistry::insert_row(row: SchemaRow<S>)`:

```rust,compiles
// From examples/registry/tests/registry_pass.rs — the expected row type
// (`SchemaRow<S>`) pins every constructor parameter:
table.insert_row(row![1_i64, None, String::from("ada"), true]);
```

Constructors without `{ ... }` remain zero-sized unit or tuple structs (`Row::Empty`). This pattern powers both `Row` and `Columns` in [`examples/registry`](../03-patterns-and-examples/example-registry.md); for self-contained nat-indexed chains, pin the index with a turbofish instead (see [Runtime Interop](runtime-and-dyn.md#2-stateful-zenum-values-inductive-runtime-structures)).

---

## 4. Pattern Matching (`match`)

`match` eliminates any expression whose type is a `zenum` (or `zstruct`) `Value`:

### Inferred vs. Explicit Scrutinee Types

When matching a bare in-scope variable whose ambient bound is already a non-indexed `Dom::Value<...>`, `as Dom::Value<...>` is optional:

```rust,compiles
zfn Flip<M: Mode::Value>: Mode::Value {
    match M {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

For compound expression scrutinees (function calls, projections, constructor applications) or **indexed GADTs** where you must bind the scrutinee's index explicitly, write `match <expr> as Dom::Value<...>`:

```rust,compiles
zfn IsEmpty<T: Type, V: TVec::Value<T>>: TBool::Value {
    use TVec::intro::*;
    match V as TVec::Value<T, N: TNat::Value = V::N> {
        VNil<T> => TBool::True,
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TBool::False,
    }
}
```

> **Indexed GADT rule:** Always bind every index ATB on an indexed `match` (`N: TNat::Value = V::N` or `N: TNat::Value = TNat::Succ<K>`). Both `rustc` and `cargo-du-t3` (`missing_atb`) enforce this so constructor index refinements stay sound.

### Exhaustiveness, Determinism & Impossible Arms (`=> !`)

- **Exhaustiveness**: Every constructor of `Dom` must appear as an arm. Missing a constructor fails in `rustc` (`E0046`) and produces a paste-ready arm snippet in `cargo-du-t3` (`missing_match_arm`).
- **Determinism**: Repeating a constructor fails in `rustc` (`E0119`) and `cargo-du-t3` (`duplicate_match_arm`).
- **Impossible arms (`=> !`)**: When a scrutinee's index rules out a constructor (for instance `VNil` when `N = TNat::Succ<K>`), mark that arm `=> !`:

```rust,compiles
zfn FocusStep<
    K: TNat::Value,
    Prev: TFin::Value<N = K>,
    S: TVec::Value<ColSpec::AsType, N = TNat::Succ<K>>,
>: ColLens::Value<S> {
    use du_t3::std::TVec::intro::*;
    match S as TVec::Value<ColSpec::AsType, N: TNat::Value = TNat::Succ<K>> {
        VNil<ColSpec::AsType> => !,
        VCons<
            ColSpec::AsType,
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType, N = K>,
        > => ColLens::Data<
            TVec::VCons<ColSpec::AsType, Head, Tail>,
            TailLens<Head, Tail, Focus<Tail, Prev>>,
        >,
    }
}
```

Notice two powerful things happening in that arm (taken straight from `examples/registry/src/lens.rs`):
1. **Cross-crate GADT arm-field ATB refinement**: Even though `TVec` comes from `du_t3::std`, the `VCons` arm can refine `Tail: TVec::Value<ColSpec::AsType, N = K>` against the ambient capture `K`, allowing `Focus<Tail, Prev>` to typecheck directly with `Prev: TFin::Value<N = K>`.
2. **Compound arm-field narrowing**: Arm fields can also add extra Rust trait or lifetime bounds alongside the narrowed domain bound — for example `Head: ColSpec::Value + 'static` (used in `FocusHead` in `examples/registry/src/lens.rs`).

### Importing Constructors Inside a `zfn`

Place `use Dom::intro::*;` at the top of a `zfn` body (before the body expression or `match`) to spell constructors unqualified in both patterns and expressions. Cross-crate domains can also be imported with the kind-tagged `use ctor Dom::Ctor;` form (see [Functions & Compute Blocks](zfn.md)).

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Forgetting a Constructor Arm

```rust,does_not_compile
zfn BadVec<T: Type, V: TVec::Value<T>>: TNat::Value {
    use TVec::intro::*;
    match V as TVec::Value<T, N: TNat::Value = V::N> {
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
    }
}
```

`cargo du-t3 check` reports the missing arm with a paste-ready skeleton (plain `rustc` rejects it with `E0046: missing: `VNil``):

```text
error: [dtt] non-exhaustive match on `du_t3::std::TVec` in `BadVec`: missing `VNil`
  --> src/lib.rs:10:9
   |
10 |     zfn BadVec<T: Type, V: TVec::Value<T>>: TNat::Value {
   |         ^^^^^^
   |
   = help: add the missing arm(s):
               VNil<T> => ...

error: aborting due to 1 previous error
```

### Mistake 2 — Omitting the ATB Index Binding on an Indexed GADT

```rust,driver_error
zfn MissingIndexAtb<T: Type, V: TVec::Value<T>>: TNat::Value {
    use TVec::intro::*;
    match V as TVec::Value<T> {
        VNil<T> => TNat::Zero,
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Succ<TNat::Zero>,
    }
}
```

`cargo du-t3 check` adds a precise `[dtt]` diagnostic alongside `rustc`'s `E0107` (the indexed `Value` judgement needs its `N` argument):

```text
error[E0107]: trait takes 2 generic arguments but 1 generic argument was supplied
...
error: [dtt] match on indexed domain `du_t3::std::TVec` in `MissingIndexAtb` must explicitly bind index `N` via `N = ...`
  --> src/lib.rs:6:9
   |
6 |     zfn MissingIndexAtb<T: Type, V: TVec::Value<T>>: TNat::Value {
   |         ^^^^^^^^^^^^^^^
   |
   = help: write `du_t3::std::TVec::Value<..., N = ...>` in the `match ... as ...` scrutinee type
```

**Fix**: write `match V as TVec::Value<T, N: TNat::Value = V::N> { ... }`.

### Mistake 3 — Calling a Non-Empty Function on `VNil`

```rust,does_not_compile
type Bad = TVec::Head<TNat::AsType, TNat::Zero, TVec::VNil<TNat::AsType>>;
```

Plain `rustc` rejects the call with **`E0271`**: `VNil`'s `N` index is `TNat::Zero`, which cannot unify with the required `TNat::Succ<TNat::Zero>`.

### Mistake 4 — Omitting `as Dom::Value` on a Compound Scrutinee

```rust,does_not_compile
zfn Bad<M: Mode::Value>: Mode::Value {
    match Mode::Safe {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

`du_t3::program!` rejects this during macro expansion:

```text
error: du_t3::program!: `match` on an expression requires an explicit scrutinee type: write `match <expr> as Dom::Value<...>`
```

**Fix**: write `match Mode::Safe as Mode::Value { ... }`, or match directly on the bare variable `match M { ... }`.