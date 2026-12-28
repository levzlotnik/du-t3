# Inductive Types, GADTs & Stateful `zenum`

A **`zenum`** declares a closed inductive type, ranging from simple enums and recursive ADTs to **indexed GADTs** and **stateful runtime inductive structures** whose constructors carry real Rust fields alongside compile-time indices.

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

#[test]
fn constructors_inhabit_their_domains() {
    type Two = Nat::Succ<Nat::Succ<Nat::Zero>>;
    type Modes = List::Cons<Mode::AsType, Mode::Fast, List::Nil<Mode::AsType>>;
    type Tag = Tagged::Wrap<u32, Tagged::Plain<u32>>;

    assert_defeq::<Two, Nat::Succ<Nat::Succ<Nat::Zero>>>();
    fn require_list<L: List::Value<Mode::AsType>>() {}
    fn require_tagged<X: Tagged::Value<u32>>() {}
    require_list::<Modes>();
    require_tagged::<Tag>();
}
```

### What `zenum Dom<Params...>` Exports

Inside `pub mod Dom`, `du_t3::program!` generates the items you use in day-to-day code:
- **`Dom::AsType<Params...>`**: the type-level name passed to `: Type` parameters (for example `TVec::Value<TNat::AsType>`).
- **`Dom::Value<Params...>`**: the sealed trait bound you write on parameters, fields, and return types inside `du_t3::program!` (for example `N: TNat::Value`).
- **`Dom::Ctor<...>`** (also re-exported under `Dom::intro::Ctor`): one `struct` per constructor, implementing `Dom::Value<Params...>`.
- **`Dom::Expr<Params...>`**: the expression bound used when calling a `zfn` returning `Dom` from plain Rust outside `du_t3::program!` (inside `program!`, write `Dom::Value<Params...>` everywhere).

*(Recursive `zenum`s also emit internal eliminator and course-of-values traits backing `match` and multi-step recursion. See [Recursion Patterns & Guaranteed Termination](recursion-and-termination.md) for how recursion behaves, and [Part V — Macro & Builtins Compiler](../05-internals/macro-compiler.md) for the full generated trait ABI.)*

---

## 2. Indexed Families (GADTs) via Associated Type Bounds

To declare indices that vary by constructor, add `: <Indices...> -> Type` after the uniform parameters and annotate each constructor with an **associated type bound (ATB)** of the form `=> Dom::Value<Params..., Idx = Expr, ...>` (for example `N = TNat::Succ<K>`):

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Length-indexed vectors: uniform element type `T`, varying length index `N`.
    zenum LenVec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => LenVec::Value<T, N = TNat::Zero>,
        VCons<T, K: TNat::Value, Head: OfType<T>, Tail: LenVec::Value<T, N = K>>
            => LenVec::Value<T, N = TNat::Succ<K>>,
    }

    /// Bounded natural numbers strictly below `N` (`0 <= i < N`).
    zenum Fin: <N: TNat::Value> -> Type {
        FZero<K: TNat::Value> => Fin::Value<N = TNat::Succ<K>>,
        FSucc<K: TNat::Value, Prev: Fin::Value<N = K>> => Fin::Value<N = TNat::Succ<K>>,
    }
}

#[test]
fn indexed_gadts_track_lengths_and_bounds() {
    type PairVec = LenVec::VCons<
        TNat::AsType,
        TNat::lit!(1),
        TNat::lit!(10),
        LenVec::VCons<TNat::AsType, TNat::Zero, TNat::lit!(20), LenVec::VNil<TNat::AsType>>,
    >;
    type OneBelowTwo = Fin::FSucc<TNat::lit!(1), Fin::FZero<TNat::Zero>>;

    fn require_len2<V: LenVec::Value<TNat::AsType, N = TNat::lit!(2)>>() {}
    fn require_below2<I: Fin::Value<N = TNat::lit!(2)>>() {}
    require_len2::<PairVec>();
    require_below2::<OneBelowTwo>();

    // Passing a length-1 vector fails with E0271 (N = Succ<Zero> != Succ<Succ<Zero>>):
    // require_len2::<LenVec::VCons<TNat::AsType, TNat::Zero, TNat::Zero, LenVec::VNil<TNat::AsType>>>();
}
```

Every index declared in `: <Indices...> -> Type` becomes an associated type on `Dom::Value`, so callers can:
- Constrain an index at a signature boundary: `V: LenVec::Value<T, N = TNat::Succ<K>>`.
- Project an index from an abstract value: `V::N`.
- Declare multi-index GADTs, such as `Coord: <N: TNat::Value, Shape: TVec::Value<Size::AsType, N = N>> -> Type` in `examples/tensor`.

---

## 3. Stateful `zenum` Constructors (Runtime Fields + Compile-Time Indices)

Any `zenum` constructor (plain, parameterized, or indexed GADT) may carry **named runtime fields** inside `{ field: Ty, ... }`:

```rust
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

For every stateful constructor `{ field: Ty, ... }`, `du_t3::program!` generates:
- A named-field `pub struct` with each declared field `pub` (plus a private `PhantomData` field).
- A plain **`pub fn new(value: CellOf<Head>, rest: Rest) -> Self`** constructor so runtime callers never touch the phantom field.

Because the constructor's GADT index `S` is computed from the `Head`/`Tail` parameters (not inferable from the cell values alone), row construction is anchored by the expected row type. `examples/registry` does this with its `row![]` builder macro and `TableRegistry::insert_row(row: SchemaRow<S>)`:

```rust
// From examples/registry/tests/registry_pass.rs: the expected row type
// (`SchemaRow<S>`) pins every constructor parameter.
table.insert_row(row![1_i64, None, String::from("ada"), true]);
```

Constructors without `{ ... }` remain zero-sized unit or tuple structs (`Row::Empty`). This pattern powers both `Row` and `Columns` in [`examples/registry`](../03-patterns-and-examples/example-registry.md); for self-contained nat-indexed chains, pin the index with a turbofish instead (see [Runtime Interop](runtime-and-dyn.md#2-stateful-zenum-values-inductive-runtime-structures)).

---

## 4. Pattern Matching (`match`)

`match` eliminates any expression whose type is a `zenum` (or `zstruct`) `Value`:

### Inferred vs. Explicit Scrutinee Types

When matching a bare in-scope variable whose ambient bound is already a non-indexed `Dom::Value<...>`, `as Dom::Value<...>` is optional:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    zenum Mode { Fast, Safe }

    zfn Flip<M: Mode::Value>: Mode::Value {
        match M {
            Mode::Fast => Mode::Safe,
            Mode::Safe => Mode::Fast,
        }
    }
}

#[test]
fn flip_toggles_mode() {
    assert_defeq::<Flip<Mode::Fast>, Mode::Safe>();
    assert_defeq::<Flip<Mode::Safe>, Mode::Fast>();
}
```

For compound expression scrutinees (function calls, projections, constructor applications) or **indexed GADTs** where you must bind the scrutinee's index explicitly, write `match <expr> as Dom::Value<...>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    zfn IsEmpty<T: Type, V: TVec::Value<T>>: TBool::Value {
        use TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = V::N> {
            VNil<T> => TBool::True,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TBool::False,
        }
    }
}

#[test]
fn is_empty_checks_vector_shape() {
    assert_defeq::<IsEmpty<TNat::AsType, TVec::VNil<TNat::AsType>>, TBool::True>();
    type V = TVec::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(4)];
    assert_defeq::<IsEmpty<TNat::AsType, V>, TBool::False>();
}
```

> **Indexed GADT rule:** Always bind every index on an indexed `match` using an ATB (`N: TNat::Value = V::N` or `N: TNat::Value = TNat::Succ<K>`). Both `rustc` and `cargo-du-t3` enforce this so constructor index refinements stay sound.

### Exhaustiveness, Determinism & Impossible Arms (`=> !`)

- **Exhaustiveness**: Every constructor of `Dom` must appear as an arm. Missing a constructor fails in `rustc` (`E0046`) and produces a paste-ready arm snippet in `cargo-du-t3` (`missing_match_arm`).
- **Determinism**: Repeating a constructor fails in `rustc` (`E0119`) and `cargo-du-t3` (`duplicate_match_arm`).
- **Impossible arms (`=> !`)**: When a scrutinee's index rules out a constructor (for instance `VNil` when `N = TNat::Succ<K>`), mark that arm `=> !`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zfn NonEmptyHead<T: Type, K: TNat::Value, V: TVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        use TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T, N = K>> => Head,
        }
    }
}

#[test]
fn non_empty_head_extracts_first_element() {
    type V = TVec::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(4)];
    assert_defeq::<NonEmptyHead<TNat::AsType, TNat::lit!(1), V>, TNat::lit!(3)>();
}
```

Here is the same `=> !` pattern at full scale in `examples/registry/src/lens.rs`, stepping past the head column of a non-empty schema:

```rust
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

Two details make that arm work cleanly across crates:
1. **Cross-crate index refinement in match arms**: Even though `TVec` comes from `du_t3::std`, the `VCons` arm refines `Tail: TVec::Value<ColSpec::AsType, N = K>` against the outer parameter `K`, so `Focus<Tail, Prev>` typechecks directly with `Prev: TFin::Value<N = K>`.
2. **Extra Rust bounds on arm fields**: Arm fields can also attach ordinary Rust trait or lifetime bounds alongside the domain bound, such as `Head: ColSpec::Value + 'static` (used in `FocusHead` in `examples/registry/src/lens.rs`).

### Importing Constructors Inside a `zfn` (`use Dom::intro::*;`)

Every `zenum Dom` re-exports all of its constructors inside the submodule `Dom::intro`. Placing `use Dom::intro::*;` at the top of a `zfn` body (before the body expression or `match`) brings those constructors into scope unqualified for both match patterns and return expressions. Cross-crate constructors can also be imported individually with the kind-tagged `use Dom::Ctor is ctor;` form (see [Functions & Compute Blocks](zfn.md)).

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Forgetting a Constructor Arm

Plain `rustc` rejects a missing arm with `E0046: missing: \`VNil\``; `cargo du-t3 check` adds a paste-ready arm skeleton.

<div class="dtt-flow" data-preset="why" data-titles="Broken / Fixed|cargo du-t3 / cargo check" data-legend="1:Function name|2:Match missing VNil|3:Suggested fix">

```rust,pane-surface
zfn /*[1*/BadVec/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
    use TVec::intro::*;
    /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
    }/*]*/
}
```

```rust,pane-surface,alt
zfn /*[1*/BadVec/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
    use TVec::intro::*;
    /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {
        /*[3*/VNil<T> => TNat::Zero,/*]*/
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
    }/*]*/
}
```

```text,pane-dtt
error: [dtt] non-exhaustive match on `du_t3::std::TVec` in `/*[1*/BadVec/*]*/`: missing `/*[3*/VNil/*]*/`
 --> src/lib.rs:5:9
  |
5 |     zfn /*[1*/BadVec/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
  |         ^^^^^^
  |
  = help: add the missing arm(s):
              /*[3*/du_t3::std::TVec::VNil<T> => .../*]*/

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error[E0046]: not all trait items implemented, missing: `/*[3*/VNil/*]*/`
 --> src/lib.rs:7:9
  |
7 |         /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {/*]*/
  |         ^^^^^ missing `/*[3*/VNil/*]*/` in implementation
  |
  = help: implement the missing item: `type VNil = /* Type */;`

For more information about this error, try `rustc --explain E0046`.
error: could not compile `zenum_m1` (lib) due to 1 previous error
```

</div>

### Mistake 2 — Omitting the Index Binding on an Indexed GADT

Although `V: TVec::Value<T>` in a signature takes only 1 generic argument (leaving `N` as an associated type), `match ... as ...` lowers to an internal matcher trait that takes both uniform parameters and every index as explicit generic arguments.

<div class="dtt-flow" data-preset="why" data-titles="Broken / Fixed|cargo du-t3 / cargo check" data-legend="1:Function name|2:Missing index N|3:Explicit index binding">

```rust,pane-surface
zfn /*[1*/MissingIndexAtb/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
    use TVec::intro::*;
    match V as /*[2*/TVec::Value<T>/*]*/ {
        VNil<T> => TNat::Zero,
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Succ<TNat::Zero>,
    }
}
```

```rust,pane-surface,alt
zfn /*[1*/MissingIndexAtb/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
    use TVec::intro::*;
    match V as /*[3*/TVec::Value<T, N: TNat::Value = V::N>/*]*/ {
        VNil<T> => TNat::Zero,
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Succ<TNat::Zero>,
    }
}
```

```text,pane-dtt
error: [dtt] match on indexed domain `du_t3::std::TVec` in `/*[1*/MissingIndexAtb/*]*/` must explicitly bind index `N` via `N = ...`
  --> src/lib.rs:6:9
   |
6 |     zfn /*[1*/MissingIndexAtb/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
   |         ^^^^^^^^^^^^^^^
   |
   = help: write `/*[3*/du_t3::std::TVec::Value<..., N = ...>/*]*/` in the `match ... as ...` scrutinee type
```

```text,pane-rustc,alt
error[E0107]: trait takes 2 generic arguments but 1 generic argument was supplied
...
```

</div>

### Mistake 3 — Calling a Non-Empty Function on `VNil`

<div class="dtt-flow" data-preset="why" data-titles="Code|cargo du-t3 / cargo check" data-legend="1:Required non-empty length|2:VNil has length Zero">

```rust,pane-surface
type Bad = TVec::Head<
    TNat::AsType,
    /*[1*/TNat::Zero/*]*/,
    /*[2*/TVec::VNil<TNat::AsType>/*]*/,
>;
```

```text,pane-dtt
error[E0277]: `ArmVNil<AsType, Zero>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
  --> src/lib.rs:12:15
   |
12 |     trigger::<Bad>();
   |               ^^^ `ArmVNil<AsType, Zero>` is not evaluable (`HasEval`)
   = note: required for `du_t3::Dtt::Evaluator` to implement `Head__CanCall<AsType, Zero, /*[2*/VNil<AsType>/*]*/>`
   = note: [dtt] DTT call/signature mismatch: check argument domain bounds and signature types

error[E0271]: type mismatch resolving `<Succ<Zero> as HasEval>::__NF == Zero`
  --> src/lib.rs:12:15
   |
12 |     trigger::<Bad>();
   |               ^^^ expected `/*[1*/Zero/*]*/`, found `/*[2*/Succ<Zero>/*]*/`
   = note: [dtt] definitional equality failed: the normalized LHS and RHS are not equal

error: aborting due to 2 previous errors
(... 30 more lines in full cargo du-t3 check output ...)
```

```text,pane-rustc,alt
error[E0277]: `ArmVNil<AsType, Zero>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
  --> src/lib.rs:12:15
   |
12 |     trigger::<Bad>();
   |               ^^^ `ArmVNil<AsType, Zero>` is not evaluable (`HasEval`)
   |
   = help: the trait `HasEval` is not implemented for `ArmVNil<AsType, Zero>`
   = note: required for `Evaluator` to implement `Head__CanCall<AsType, Zero, /*[2*/VNil<AsType>/*]*/>`
   = note: required for `Head<AsType, /*[1*/Zero/*]*/, /*[2*/VNil<AsType>/*]*/>` to implement `du_t3::OfType<du_t3::std::TNat::AsType>`

error[E0271]: type mismatch resolving `<Succ<Zero> as HasEval>::__NF == Zero`
  --> src/lib.rs:12:15
   |
12 |     trigger::<Bad>();
   |               ^^^ expected `/*[1*/Zero/*]*/`, found `/*[2*/Succ<Zero>/*]*/`
(... 26 more lines in full rustc output ...)
```

</div>

### Mistake 4 — Omitting `as Dom::Value` on a Compound Scrutinee

<div class="dtt-flow" data-preset="why" data-titles="Broken / Fixed|cargo du-t3 / cargo check" data-legend="1:Compound scrutinee|2:Explicit type required">

```rust,pane-surface
zfn Bad<M: Mode::Value>: Mode::Value {
    match /*[1*/Mode::Safe/*]*/ {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

```rust,pane-surface,alt
zfn Bad<M: Mode::Value>: Mode::Value {
    match /*[1*/Mode::Safe/*]*/ /*[2*/as Mode::Value/*]*/ {
        Mode::Fast => Mode::Safe,
        Mode::Safe => Mode::Fast,
    }
}
```

```text,pane-dtt
error: du_t3::program!: `match` on an expression requires an explicit scrutinee type: write `/*[2*/match <expr> as Dom::Value<...>/*]*/`
 --> src/lib.rs:7:15
  |
7 |         match /*[1*/Mode::Safe/*]*/ {
  |               ^^^^

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error: du_t3::program!: `match` on an expression requires an explicit scrutinee type: write `/*[2*/match <expr> as Dom::Value<...>/*]*/`
 --> src/lib.rs:7:15
  |
7 |         match /*[1*/Mode::Safe/*]*/ {
  |               ^^^^

error: could not compile `zenum_m4` (lib) due to 1 previous error
```

</div>

*(Proc-macro `compile_error!` fires before the `cargo-du-t3` driver runs, so both outputs are identical. Or match directly on the bare variable `match M { ... }`.)*
