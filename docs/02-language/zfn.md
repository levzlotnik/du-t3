# Functions & Compute Blocks (`zfn`)

Type-level computation in `du-t3` is written with **`zfn`** (standalone or attached to a domain via `impl zenum|zstruct Dom { ... }`) and **`{ let ...; ... }` compute blocks**. `rustc`'s trait solver evaluates every `zfn` at compile time, and structural recursion is checked for termination at definition time.

---

## 1. Standalone `zfn` & `where` Clauses

A `zfn` declares a total type-level function with `<...>` generic parameters, a return bound (`Nat::Value`, `OfType<T>`, `Type`, ...), and an optional `where` clause:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    use TBool::Not is zfn;
    use TNat::Add is zfn;

    /// Standalone unary function.
    zfn Double<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }

    /// Function with an `IsDefEq` precondition in its `where` clause.
    zfn SameSum<A: TNat::Value, B: TNat::Value>: TNat::Value
    where
        A: IsDefEq<B>,
    {
        Add<A, B>
    }

    /// Mixing ordinary Rust trait bounds with DTT parameters.
    zfn KeepDisplay<T: ::core::fmt::Display, B: TBool::Value>: TBool::Value {
        Not<B>
    }
}

#[test]
fn standalone_zfns_evaluate() {
    assert_defeq::<Double<TNat::lit!(4)>, TNat::lit!(8)>();
    assert_defeq::<SameSum<TNat::lit!(3), TNat::Add<TNat::lit!(1), TNat::lit!(2)>>, TNat::lit!(6)>();
    assert_defeq::<KeepDisplay<String, TBool::True>, TBool::False>();
}
```

### Kind-Tagged Imports (`use ... is ...`) & External Declarations (`extern ... is ...`)

Cross-crate `zfn`s, records, constructors, and Pi signatures are imported with **kind-tagged `use` items**, or registered without emitting Rust `use` statements via **`extern`** when already in scope:

```rust
du_t3::program! {
    // Mixed-kind import tree with `self is zenum`, constructors, functions, and aliases:
    use du_t3::std::TNat::{self is zenum, Zero is ctor, Succ is ctor, Add is zfn, Mul is zfn as NatMul};
    // Group-trailing kind tag:
    use TNat::{Add, Mul} is zfn;
    // Register already-in-scope external items without emitting Rust `use` statements:
    extern TNat::{Add, Mul} is zfn;
    extern { TFn, TFn2 } is decl zfn;
    extern MyRecord is zstruct;
}
```

- **`[pub] use <tree>;`** always emits Rust `use` statements, requires a qualified path, forbids `as _`, and supports per-leaf `is <kind>` (`zfn`, `ctor`, `zenum`, `zstruct`, `decl zfn`), group-trailing `{...} is <kind>`, `self is <kind>` inside braces, and `as Alias` (before or after `is <kind>`):
  - **`is zfn`** imports a type-level function together with its `Name__Lambda` handle and internal call plumbing (`as NatMul` renames every bound item together).
  - **`is ctor`** imports a `zenum` constructor and its `Ctor__Lambda` handle.
  - **`is zenum` / `is zstruct` / `is decl zfn`** imports the domain module or Pi signature itself.
  - Adding `pub` re-exports the binding from the block's enclosing scope.
- **`extern <tree>;`** never emits Rust `use` statements; it registers already-in-scope `zfn`, `zstruct`, and `decl zfn` paths (e.g. from an outer `use du_t3::std::*;`) so `program!` threads their evaluation and projection plumbing automatically. `extern` rejects `pub`, `as ...`, and `zenum`/`ctor` (which already work without `extern`).
- Same-block `zfn`s, `decl zfn` applications (`Sig::App` / `Sig::Lambda`), and `zstruct` projections (`Dom::Field`) resolve automatically, with no `use` or `extern` needed.

### Calling a `zfn`: the Four Handles

Every `zfn Name<Args...>: RetBound` shows up in user code in four ways:
- **`Name<Args...>`**: the **direct call**, evaluated on demand by `rustc`'s trait solver. Use it in expression positions, return types, and `type` aliases (`assert_defeq::<Double<TNat::lit!(4)>, TNat::lit!(8)>()`).
- **`Eval<Name<Args...>>`**: the **evaluated normal form** of the call. Use it inside bounds over the result (e.g. `Eval<Numel<S>>: TNat::Reify`) or when passing a computed result to a runtime struct that expects a `Dom::Value`.
- **`Name<Args...>: RetDom::Value`** *(inside `du_t3::program!`)* / **`Name<Args...>: RetDom::Expr`** *(in plain Rust outside `du_t3::program!`)*: the bound you add on a generic Rust function when calling `Name<...>` over abstract type parameters. Inside `du_t3::program!`, regular Rust `fn`/`impl` blocks rewrite `::Value` to the right calling bound automatically; constructors never need a calling bound.
- **`Name__Lambda`**: the zero-generic **function handle** passed to higher-order `decl zfn` lambdas: `Sig::Lambda<..., Name__Lambda>` (see [Pi Signatures & Attachments](pi-and-attachments.md)).

### Equality Bounds Inside `du_t3::program!`: `:=` vs. `Eval<L> = R`

Regular Rust `fn`/`impl` blocks placed inside `du_t3::program!` support two equality forms:

- **`L := R` (definitional equality):** checks that `L` and `R` normalize to the same value, such as `GridLayout::Cols<LA> := GridLayout::Rows<LB>` or `Size::Le<Cosize, BufLen> := TBool::True`. Even when `L` is a `Value`-bounded generic parameter (like `D := TNat::Zero`), `program!` orients the underlying `IsDefEq` bound cleanly so `rustc` never hits conflicting normal-form bounds.
- **`Eval<L> = R` (directional unification):** pins the normalized result of `L` to `R` so `rustc` **infers** generic parameters inside `R` from `L` without turbofish at call sites:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zstruct GridLayout {
        type Shape: TVec::Value<TNat::AsType, N = TNat::lit!(2)>;
    }

    zfn MakeLayout<R: TNat::Value, C: TNat::Value>: GridLayout::Value {
        GridLayout::Value {
            type Shape = TVec::lit![TNat::AsType; R, C];
        }
    }
}

pub struct Grid<L: GridLayout::Value>(core::marker::PhantomData<L>);

du_t3::program! {
    extern GridLayout is zstruct;
    extern MakeLayout is zfn;

    pub fn matmul<LA, LB, R, K, C>(_a: &Grid<LA>, _b: &Grid<LB>) -> Grid<Eval<MakeLayout<R, C>>>
    where
        LA: GridLayout::Value,
        LB: GridLayout::Value,
        R: TNat::Value,
        K: TNat::Value,
        C: TNat::Value,
        Eval<GridLayout::Shape<LA>> = TVec::lit![TNat::AsType; R, K],
        Eval<GridLayout::Shape<LB>> = TVec::lit![TNat::AsType; K, C],
        MakeLayout<R, C>: GridLayout::Value,
    {
        Grid(core::marker::PhantomData)
    }
}

#[test]
fn matmul_infers_dimensions_without_turbofish() {
    let a: Grid<Eval<MakeLayout<TNat::lit!(2), TNat::lit!(3)>>> = Grid(core::marker::PhantomData);
    let b: Grid<Eval<MakeLayout<TNat::lit!(3), TNat::lit!(4)>>> = Grid(core::marker::PhantomData);
    // R = 2, K = 3, and C = 4 are inferred from `a` and `b` with no turbofish.
    let _c: Grid<Eval<MakeLayout<TNat::lit!(2), TNat::lit!(4)>>> = matmul(&a, &b);
}
```

Use quoting type aliases (`type Buf<N, T> = Buffer<Eval<N>, T>;`) whenever a runtime struct expects an evaluated `Dom::Value` parameter from a computed `zfn` expression.

---

## 2. Associated `zfn`s Inside `impl zenum|zstruct Dom { ... }`

Attach operations directly to a `zenum` or `zstruct` declared in the same `du_t3::program!` block using the matching kind tag (`impl zenum Dom` or `impl zstruct Dom`; untagged `impl` blocks inside `program!` are regular Rust `impl`s). The `Self` receiver parameter expands to `__Self: Dom::Value<...>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    /// Strictly positive Peano natural numbers (`>= 1`, from `examples/tensor`).
    zenum Size {
        One,
        Succ<S: Size::Value>,
    }

    impl zenum Size {
        /// Addition on positive sizes: `1 + other = Succ<other>`, `(s + 1) + other = Succ<s + other>`.
        zfn Add<Self, Other: Size::Value>: Size::Value {
            use Size::intro::*;
            match Self {
                One => Succ<Other>,
                Succ<S: Size::Value> => Succ<Add<S, Other>>,
            }
        }

        /// Multiplication on positive sizes.
        zfn Mul<Self, Other: Size::Value>: Size::Value {
            use Size::intro::*;
            match Self {
                One => Other,
                Succ<S: Size::Value> => Size::Add<Other, Mul<S, Other>>,
            }
        }

        /// Nested match: `Self <= Other` as a compile-time `TBool`.
        zfn Le<Self, Other: Size::Value>: TBool::Value {
            use Size::intro::*;
            match Self {
                One => TBool::True,
                Succ<S: Size::Value> => match Other {
                    One => TBool::False,
                    Succ<O: Size::Value> => Le<S, O>,
                },
            }
        }
    }
}

#[test]
fn size_associated_zfns_evaluate() {
    type Two = Size::Succ<Size::One>;
    type Three = Size::Succ<Two>;
    type Five = Size::Succ<Size::Succ<Three>>;
    type Six = Size::Succ<Five>;

    assert_defeq::<Size::Add<Two, Three>, Five>();
    assert_defeq::<Size::Mul<Two, Three>, Six>();
    assert_defeq::<Size::Le<Two, Three>, TBool::True>();
    assert_defeq::<Size::Le<Three, Two>, TBool::False>();
}
```

### Parameter Order on Associated `zfn`s

When calling an associated `zfn` (`Dom::Op<...>`), arguments follow a predictable order:
1. Domain lifetimes (`'a...`)
2. Domain `: Type` parameters
3. Operation `: Type` parameters
4. Value parameters (including `Self` in its declared position)

Examples from `du_t3::std`:
- `TNat::Add<A, B>` (no `: Type` params)
- `TList::Append<T, L1, L2>` (domain param `T`, then `Self = L1`, then `L2`)
- `TList::Map<T, L, U, F>` (domain param `T`, then `Self = L`, op param `U`, then `F`)
- `TVec::Zip<T, U, V2, V>` (domain param `T`, op param `U`, then `V2`, then `Self = V`, since `Self` is declared last)

> **Sibling calls inside `impl zenum|zstruct Dom`:** call a sibling `zfn` through its domain path (`Nat::Add<M, Mul<K, M>>`) or import/register it with `use ... is zfn` / `extern ... is zfn`; only top-level same-block `zfn`s resolve unqualified.

---

## 3. Compute Blocks (`{ let ...; ... }`)

Any `zfn` body or `match` arm can open a compute block with one or more sequential `let Name: Bound = Expr;` bindings before any tail expression (`match`, inline `zstruct` literal, constructor, call, or `?hole`). Each `let` is evaluated once and shared by every downstream binding that references it, so diamond-shaped dependency graphs stay linear in size rather than re-evaluating shared subexpressions.

### Example A — Chaining Intermediate Computations

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use TNat::Add is zfn;

    zfn QuadruplePlusOne<N: TNat::Value>: TNat::Value {
        let Twice: TNat::Value = Add<N, N>;
        let FourTimes: TNat::Value = Add<Twice, Twice>;
        TNat::Succ<FourTimes>
    }
}

#[test]
fn quadruple_plus_one_evaluates() {
    assert_defeq::<QuadruplePlusOne<TNat::lit!(3)>, TNat::lit!(13)>();
}
```

### Example B — Inferred `match` Directly Over a `let` Binding

A tail `match` inside a compute block can infer its scrutinee domain from an earlier `let`'s declared bound:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    zenum Mode { Fast, Safe }

    zfn FlipOnce<M: Mode::Value>: Mode::Value {
        match M {
            Mode::Fast => Mode::Safe,
            Mode::Safe => Mode::Fast,
        }
    }

    zfn FlipTwice<M: Mode::Value>: Mode::Value {
        let Once: Mode::Value = FlipOnce<M>;
        // `Once` is an in-scope variable bounded by `Mode::Value`, so `as Mode::Value` is optional.
        match Once {
            Mode::Fast => Mode::Safe,
            Mode::Safe => Mode::Fast,
        }
    }
}

#[test]
fn flip_twice_is_identity() {
    assert_defeq::<FlipTwice<Mode::Fast>, Mode::Fast>();
    assert_defeq::<FlipTwice<Mode::Safe>, Mode::Safe>();
}
```

### Example C — Computing a `zstruct` Witness Inside a `match` Arm

In `examples/registry/src/kind.rs`, every arm of `ColKind::Repr` opens a compute block to call `WrapType` once and project its fields (`NullableType::Ty<NullTy>`, `<NullTy as NullableType::Value>::IS_NULLABLE`, `<NullTy as NullableType::Value>::format_value`) into the returned `ColRepr` literal:

```rust
ColKind::Int => {
    let NullTy: NullableType::Value = WrapType<i64, Nullable>;
    ColRepr::Value {
        type Kind = ColKind::Int;
        type Nullable = Nullable;
        type CellTy = NullableType::Ty<NullTy>;
        const KIND_TAG: &'static str = "Int";
        const IS_NULLABLE: bool = <NullTy as NullableType::Value>::IS_NULLABLE;
        fn format_value(cell: &Self::CellTy) -> String {
            <NullTy as NullableType::Value>::format_value(cell)
        }
    }
}
```

Every `let` checks `Expr: Bound` directly at definition time, catching type mismatches on the binding itself instead of letting them cascade into confusing downstream errors.

---

## 4. Large Elimination (Computing `Type`s)

A `zfn` can return `: Type` directly, computing which DTT type a term inhabits from a compile-time value:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Large elimination: choose between two DTT `Type`s based on a `TBool`.
    zfn PickType<B: TBool::Value, T: Type, F: Type>: Type {
        match B {
            TBool::True => T,
            TBool::False => F,
        }
    }
}

/// Because `OfType<T>` checks via `IsDefEq`, a `TNat` term checks cleanly against
/// the unevaluated type expression `PickType<TBool::True, TNat::AsType, TBool::AsType>`.
fn accepts_picked<X: OfType<PickType<TBool::True, TNat::AsType, TBool::AsType>>>() {}

#[test]
fn large_elimination_conversion_works() {
    accepts_picked::<TNat::lit!(7)>();
}
```

---

## 5. Recursion & Termination

`du_t3::program!` automatically recognizes all standard structural recursion shapes and guarantees termination by construction (see [Recursion Patterns & Guaranteed Termination](recursion-and-termination.md) for a full walkthrough with examples):

- **Non-recursive `match`**: straightforward case analysis with no recursive calls.
- **1-step structural recursion**: recursing on an immediate constructor field (`K` from `Succ<K>`, `Tail` from `Cons<Head, Tail>`) with fixed extra arguments (e.g. `Add`, `VecAppend`, `Fam`).
- **1-step recursion with changing accumulators / parallel structures**: shrinking the matched parameter while updating accumulators or peeling a second structure alongside it (e.g. `Foldl`, `TVec::Zip`, `TVec::Index`).
- **Multi-step / course-of-values recursion**: destructuring two or more constructors deep and recursing on *any* strictly smaller sub-term, including both child and grandchild in the same arm (e.g. `Half`, `Fib`, nested tree walks, and 2-step `-> Type` functions).

Because multi-step recursion only exposes answers for **structurally smaller sub-terms**, a growing or sideways recursive call is rejected **at definition time** by `rustc` with `E0277`, with no call sites required:

```rust,does_not_compile
zfn Grow<N: TNat::Value>: TNat::Value {
    match N {
        TNat::Zero => TNat::Zero,
        TNat::Succ<K: TNat::Value> => Grow<TNat::Succ<TNat::Succ<K>>>,
    }
}
```

```text
error[E0277]: `Succ<Succ<K>>` is not a structurally smaller sub-term available in `__Below`
```

*(For the internal trait lowering strategies behind these recursion shapes, see [Part V — Macro & Builtins Compiler](../05-internals/macro-compiler.md#5-recursor-first-recursion-analyzerecursionrs).)*

### Example: Valid Mutual Recursion

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// `IsEven` and `IsOdd` call each other on strictly smaller predecessor `K < N`.
    zfn IsEven<N: TNat::Value>: TBool::Value {
        match N {
            TNat::Zero => TBool::True,
            TNat::Succ<K: TNat::Value> => IsOdd<K>,
        }
    }

    zfn IsOdd<N: TNat::Value>: TBool::Value {
        match N {
            TNat::Zero => TBool::False,
            TNat::Succ<K: TNat::Value> => IsEven<K>,
        }
    }
}

#[test]
fn mutual_even_odd_evaluates() {
    assert_defeq::<IsEven<TNat::lit!(4)>, TBool::True>();
    assert_defeq::<IsOdd<TNat::lit!(4)>, TBool::False>();
    assert_defeq::<IsOdd<TNat::lit!(5)>, TBool::True>();
}
```

Both `IsEven -> IsOdd -> IsEven` and `IsOdd -> IsEven -> IsOdd` strictly shrink `N` at every step, so `cargo-du-t3`'s termination checker accepts them immediately (and skips unfinished `?name` holes so you can develop recursive functions incrementally).

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Wrong `let` Bound Inside a Compute Block

```rust,does_not_compile
// With `Mode` and `Double` as defined earlier in this chapter:
zfn BadLetRecursive<N: TNat::Value>: TNat::Value {
    {
        let S: Mode::Value = Double<N>;
        N
    }
}
```

`cargo du-t3 check` pinpoints the exact `let` line with a one-liner, while plain `rustc` buries the problem in a cascade of `E0277` no-normal-form / sealed-domain errors:

```text
error: [dtt] let binding `S` in `BadLetRecursive` expects `Mode::Value`, but `Double<N>` has type `du_t3::std::TNat::AsType`
  --> src/lib.rs:14:13
   |
14 |             let S: Mode::Value = Double<N>;
   |             ^^^
```

### Mistake 2 — Non-Terminating Mutual Recursion (Rejected by the Structural Check)

```rust,driver_error
zfn Ping<N: TNat::Value>: TNat::Value {
    Pong<N>
}

zfn Pong<N: TNat::Value>: TNat::Value {
    Ping<N>
}
```

`cargo du-t3 check` rejects the cycle proactively with the exact call-graph trace:

```text
error: [dtt] potential non-termination in `Ping`: recursive call cycle has no strictly decreasing structural parameter
  --> src/lib.rs:6:9
   |
6 |     zfn Ping<N: TNat::Value>: TNat::Value {
   |         ^^^^
   |
   = help: ensure every recursive call passes a strictly smaller pattern-bound subterm along some parameter
   = note: cycle: Ping -> Pong -> Ping
```

**Fix**: match on `N` and recurse on the pattern-bound predecessor `K` inside `TNat::Succ<K: TNat::Value>`.

### Mistake 3 — Calling a `zfn` with an Unsatisfied `where` Precondition

```rust,does_not_compile
struct NotDisplay;

// Fails with E0277: `NotDisplay: core::fmt::Display` is not satisfied.
type Bad = KeepDisplay<NotDisplay, TBool::True>;
```
