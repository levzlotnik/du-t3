# Inductive Types & Indexed Families (`zenum`)

A `zenum` declares a closed inductive type — either a plain algebraic data type or an **indexed family (GADT)** whose constructors fix Associated Type Bounds (ATBs) on the domain's `AsTrait`.

---

## Plain & Parameterized `zenum`

```rust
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

Inside `pub mod Dom`, you get:
- **`Dom::AsType<Params...>`** — the reflected type former (`impl Type`).
- **`Dom::AsTrait<Params...>`** — the sealed point judgement (`formation::Gate + TypeCheck<AsType<...>> + HasElim<...> + Eval`).
- **`Dom::Ctor<...>`** (also under `Dom::intro::Ctor`) — every constructor as a zero-sized `struct`, implementing `Dom::AsTrait<...>`.
- **`Dom::Motive`, `Dom::Matcher`, `Dom::HasElim`** (under `Dom::elim`) — the structural eliminator lowered automatically by `match`.

> **Convention:** Always spell domain bounds as `Dom::AsTrait<...>` and pass `Dom::AsType<...>` where a `: Type` argument is expected (for example `List::AsTrait<Nat::AsType>`).

---

## Indexed Families (GADTs) via Associated Type Bounds

To declare indices that vary by constructor, add `: <Indices...> -> Type` after the uniform parameters and annotate each constructor with `=> Dom::AsTrait<Params..., Idx = Expr, ...>`:

```rust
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
- Constrain an index at a signature boundary: `V: Vec::AsTrait<T, N = TNat::Succ<K>>`
- Project an index from an abstract value: `V::N`
- Declare multi-index GADTs (for example `State: <P: Phase::AsTrait, Credits: TNat::AsTrait> -> Type` in `examples/protocol`, or `Instr: <In: TNat::AsTrait, Out: TNat::AsTrait> -> Type` in `examples/bytecode`).

---

## Pattern Matching (`match`)

`match` eliminates any expression whose type is a `zenum` (or `zstruct`) `AsTrait`:

### 1. Inferred vs. Explicit Scrutinee Types

When matching an in-scope variable whose bound is already `Dom::AsTrait<...>`, `as Dom::AsTrait<...>` is optional:

```rust
zfn Flip<M: Mode::AsTrait>: Mode::AsTrait {
    match M {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

For compound expression scrutinees (calls, projections, constructor expressions) or indexed GADTs where you want to bind the scrutinee's index explicitly, write `match <expr> as Dom::AsTrait<...>`:

```rust
zfn IsEmpty<T: Type, V: Vec::AsTrait<T>>: TBool::AsTrait {
    use Vec::intro::*;
    match V as Vec::AsTrait<T, N: TNat::AsTrait = V::N> {
        VNil<T> => TBool::True,
        VCons<T, K: TNat::AsTrait, H: TypeCheck<T>, Tail: Vec::AsTrait<T, N = K>> => TBool::False,
    }
}
```

> **Indexed GADT rule:** Always bind every index ATB on an indexed `match` (`N: TNat::AsTrait = V::N` or `N: TNat::AsTrait = TNat::Succ<K>`). Both `rustc` and `cargo-du-t3` (`missing_atb`) enforce this so constructor index refinements stay sound.

### 2. Exhaustiveness, Determinism & Impossible Arms (`=> !`)

- **Exhaustiveness**: Every constructor of `Dom` must appear as an arm. Missing a constructor fails in `rustc` (`E0046`) and produces a paste-ready arm snippet in `cargo-du-t3` (`missing_match_arm`).
- **Determinism**: Repeating a constructor fails in `rustc` (`E0119`) and `cargo-du-t3` (`duplicate_match_arm`).
- **Impossible arms (`=> !`)**: When a scrutinee's index rules out a constructor (for instance `VNil` when `N = TNat::Succ<K>`), mark that arm `=> !`:

```rust
zfn Head<T: Type, K: TNat::AsTrait, V: Vec::AsTrait<T, N = TNat::Succ<K>>>: TypeCheck<T> {
    use Vec::intro::*;
    match V as Vec::AsTrait<T, N: TNat::AsTrait = TNat::Succ<K>> {
        VNil<T> => !,
        VCons<T, M: TNat::AsTrait, H: TypeCheck<T>, Tail: Vec::AsTrait<T, N = M>> => H,
    }
}
```

An `=> !` arm omits `Eval` and `ArmCheck` on its lowered arm carrier, so any unreachable index works cleanly — while accidentally invoking `Head` on `VNil` is rejected at compile time (`E0271` / `E0277`).

### 3. Importing Constructors Inside a `zfn`

Use a leading `use Dom::intro::*;` inside a `zfn` body to spell constructors unqualified in both patterns and expressions.[^use-placement]

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Forgetting a Constructor Arm

Omitting `VNil` when matching on `Vec`:

```rust
/// Does NOT compile: missing `VNil` arm.
zfn BadVec<T: Type, V: Vec::AsTrait<T>>: Nat::AsTrait {
    use Vec::intro::*;
    match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Nat::Zero,
    }
}
```

`cargo du-t3 check` reports the missing arm with a paste-ready skeleton (plain `rustc` rejects it with `E0046: missing: VNil`):

```text
error: [dtt] non-exhaustive match on `Vec` in `BadVec`: missing `VNil`
  --> src/lib.rs:10:9
   |
10 |     zfn BadVec<T: Type, V: Vec::AsTrait<T>>: Nat::AsTrait {
   |         ^^^^^^
   |
   = help: add the missing arm(s):
               VNil<T> => ...

error: aborting due to 1 previous error
```

### Mistake 2 — Omitting the ATB Index Binding on an Indexed GADT

Matching on an indexed `Vec` without binding `N = ...`:

```rust
/// Does NOT compile: `Vec` is indexed by `N`, so `match` must bind `N`.
zfn MissingIndexAtb<T: Type, V: Vec::AsTrait<T>>: Nat::AsTrait {
    use Vec::intro::*;
    match V as Vec::AsTrait<T> {
        VNil<T> => Nat::Zero,
        VCons<T, K: Nat::AsTrait, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = K>> => Nat::Succ<K>,
    }
}
```

`cargo du-t3 check` catches this before `rustc` ever reaches trait-solver errors:

```text
error: [dtt] match on indexed domain `Vec` in `MissingIndexAtb` must explicitly bind index `N` via `N = ...`
 --> src/lib.rs:6:9
  |
6 |     zfn MissingIndexAtb<T: Type, V: Vec::AsTrait<T>>: Nat::AsTrait {
  |         ^^^^^^^^^^^^^^^
  |
  = help: write `Vec::AsTrait<..., N = ...>` in the `match ... as ...` scrutinee type

error: aborting due to 1 previous error
```

**Fix**: write `match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> { ... }`.

### Mistake 3 — Calling a Non-Empty Function on `VNil`

Calling `Head` (which requires `N = TNat::Succ<K>`) on an empty vector `VNil`:

```rust
/// Does NOT compile: `VNil` fixes `N = Zero`, not `Succ<Zero>`.
type Bad = Head::Call<TNat::AsType, TNat::Zero, Vec::VNil<TNat::AsType>>;
```

Plain `rustc` rejects the call with **`E0271`** (`type mismatch resolving <VNil<...> as HasElim<...>>::N == Succ<Zero>` — expected `Succ<Zero>`, found `Zero`).

### Mistake 4 — Omitting `as Dom::AsTrait` on a Compound Scrutinee

```rust
/// Does NOT compile: `Mode::Safe` is a compound expression, not a bare in-scope variable.
zfn Bad<M: Mode::AsTrait>: Mode::AsTrait {
    match Mode::Safe {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

`du_t3::program!` rejects this immediately during macro expansion:

```text
error: du_t3::program!: `match` on a compound expression requires an explicit scrutinee type; write `match <expr> as Dom::AsTrait<...>`
```

**Fix**: write `match Mode::Safe as Mode::AsTrait { ... }`, or match directly on the bare variable `match M { ... }`.

[^use-placement]: `use` items must appear at the top of a `zfn` body before the expression or `match`.
