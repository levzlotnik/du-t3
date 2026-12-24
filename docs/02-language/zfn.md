# Functions & Compute Blocks (`zfn`)

Type-level computation in `du-t3` is written with **`zfn`** (standalone or attached to a domain via `impl zenum|zstruct Dom { ... }`) and **`{ let ...; ... }` compute blocks**. Every `zfn` is evaluated by `rustc`'s trait solver (normalization by evaluation through `HasEval`) and verified for termination at definition time by the macro's recursor-first classification plus `cargo-du-t3`'s structural termination pass.

---

## 1. Standalone `zfn` & `where` Clauses

A `zfn` declares a total type-level function with a `<...>` parameter telescope, a return bound (`Nat::Value`, `OfType<T>`, `Type`, ...), and an optional `where` clause:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    use zfn TBool::Not;
    use zfn TNat::Add;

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

### Kind-Tagged Imports Inside `program!`

Cross-crate clause-functions and signatures are brought into scope with **kind-tagged `use` items** at the top of the block:

```rust,compiles
du_t3::program! {
    use zfn TNat::{Add, Mul as NatMul, Sub as _};
    use decl zfn TFn;
    use ctor MyDomain::SomeCtor;
    use zenum OtherDomain;
    use zstruct MyRecord;
    ...
}
```

- **`use zfn <tree>;`** binds `Name`, `Name__CanCall`, `Name__LocalEval`, and `Name__Lambda` (so `as NatMul` re-aliases all four, and `as _` registers the path without emitting a Rust `use`).
- **`use ctor <tree>;`** binds `Name`, `Name__CanCall`, and `Name__Lambda` for a constructor.
- **`use zenum|zstruct|decl zfn <tree>;`** binds the domain module / Pi signature itself.
- **`[pub] use ...`** re-exports the binding from the block's enclosing scope.
- Same-block `zfn`s, `decl zfn` applications (`Sig::App` / `Sig::Lambda`), and `zstruct` projections (`Dom::Field`) resolve automatically — no import needed.

### Calling a `zfn`: the Four Handles

Every `zfn Name<Args...>: RetBound` exports four handles:
- **`Name<Args...>`** — the **direct call**: an unevaluated `Expr` that `HasEval` normalizes on demand. Use it in expression positions, return types, and `type` aliases (`assert_defeq::<Double<TNat::lit!(4)>, TNat::lit!(8)>()`).
- **`Eval<Name<Args...>>`** — the **evaluated normal form** (`<Name<...> as HasEval>::__NF`). Use it inside bounds over the result, e.g. `Eval<Numel<S>>: TNat::Reify`.
- **`Name<Args...>: RetDom::Value`** (inside `du_t3::program!`) / **`Name<Args...>: RetDom::Expr`** (in plain Rust outside `du_t3::program!`) — the calling bound for calling `Name<...>` over abstract arguments from generic Rust code (inside `du_t3::program!`, regular Rust `fn`/`impl` items automatically lower `::Value` to `::Expr` and synthesize `Dtt::Evaluator: Name__CanCall<...>`). Constructors keep unconditional deep-NbE `impl HasEval`, so only clause-functions need this bound.
- **`Name__Lambda`** — the zero-generic **function handle** passed to higher-order `decl zfn` lambdas: `Sig::Lambda<..., Name__Lambda>` (see [Pi Signatures & Attachments](pi-and-attachments.md)).

### Equality Bounds Inside `du_t3::program!`: `:=` vs. `Eval<L> = R`

Regular Rust `fn`/`impl` blocks placed inside `du_t3::program!` support two clean equality forms:

- **`L := R` (definitional equality):** lowers to `L: IsDefEq<R>` (and auto-flips to `R: IsDefEq<L>` when `L` is a `Value`-typed parameter and `R` is concrete/an expression). Use `:=` to **check** that two expressions normalize to the same value — e.g. `GridLayout::Cols<LA> := GridLayout::Rows<LB>` or `Size::Le<Cosize, BufLen> := TBool::True`.
- **`Eval<L> = R` (directional unification):** lowers to `L: HasEval<__NF = R>` so `rustc` **infers** generic parameters inside `R` from `L` without turbofish at call sites — e.g.:

```rust,compiles
du_t3::program! {
    use zfn TensorLayout::Shape as _;

    pub fn matmul<LA, LB, R, K, C>(a: &Grid<LA>, b: &Grid<LB>) -> Grid<Eval<MakeLayout<R, C>>>
    where
        LA: GridLayout::Value,
        LB: GridLayout::Value,
        R: Size::Value,
        K: Size::Value,
        C: Size::Value,
        Eval<TensorLayout::Shape<TNat::lit!(2), LA>> = Shape2<R, K>,
        Eval<TensorLayout::Shape<TNat::lit!(2), LB>> = Shape2<K, C>,
        MakeLayout<R, C>: GridLayout::Value,
    {
        /* ... */
    }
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
```

### Telescope Order on Associated `zfn`s

When calling an associated `zfn` (`Dom::Op<...>`), arguments follow a predictable order:
1. Domain lifetimes (`'a...`)
2. Domain `: Type` parameters
3. Operation `: Type` parameters
4. Term parameters (including `Self` in its declared position)

Examples from `du_t3::std`:
- `TNat::Add<A, B>` (no `: Type` params)
- `TList::Append<T, L1, L2>` (domain param `T`, then `Self = L1`, then `L2`)
- `TList::Map<T, L, U, F>` (domain param `T`, then `Self = L`, op param `U`, then `F`)
- `TVec::Zip<T, U, V2, V>` (domain param `T`, op param `U`, then `V2`, then `Self = V` — `Self` is declared last)

> **Sibling calls inside `impl zenum|zstruct Dom`:** spell a sibling clause-function through its domain path (`Nat::Add<M, Mul<K, M>>`) or import it with `use zfn ...`; only top-level same-block `zfn`s resolve unqualified.

---

## 3. Compute Blocks (`{ let ...; ... }`)

Any `zfn` body or `match` arm can open a compute block with one or more sequential `let Name: Bound = Expr;` bindings before any tail expression (`match`, inline `zstruct` literal, constructor, call, or `?hole`). Rigid `let`s are grouped by **topological frontier** into `_Let_0..=_Let_d` layer traits (`Dtt::ComputeBlockLayer`), so a diamond DAG of *N* bindings costs *O(N)* — the 37-`let` `MulAddBits` stress test collapses to 10 frontier traits.

### Example A — Chaining Intermediate Computations

```rust,compiles
du_t3::program! {
    use zfn TNat::Add;

    zfn QuadruplePlusOne<N: TNat::Value>: TNat::Value {
        let Twice: TNat::Value = Add<N, N>;
        let FourTimes: TNat::Value = Add<Twice, Twice>;
        TNat::Succ<FourTimes>
    }
}
```

### Example B — Inferred `match` Directly Over a `let` Binding

A tail `match` inside a compute block can even **infer its scrutinee domain** from an earlier `let`'s declared bound:

```rust,compiles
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
        // `Once` is an in-scope variable bounded by `Mode::Value`, so `as Mode::Value` is optional!
        match Once {
            Mode::Fast => Mode::Safe,
            Mode::Safe => Mode::Fast,
        }
    }
}
```

### Example C — Computing a `zstruct` Witness Inside a `match` Arm

In `examples/registry/src/kind.rs`, every arm of `ColKind::Repr` opens a compute block to call `WrapType` once and project its fields (`NullableType::Ty<NullTy>`, `<NullTy as NullableType::Value>::IS_NULLABLE`, `<NullTy as NullableType::Value>::format_value`) into the returned `ColRepr` literal:

```rust,compiles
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

Every `let` checks `Expr: Bound` directly at definition time (via `Dtt::Evaluator: Expr__CanCall<...>` frontier layers), preventing confusing downstream errors or solver recursion overflows.

---

## 4. Large Elimination (Computing `Type`s)

A `zfn` can return `: Type` directly — computing which DTT type a term inhabits from a compile-time value:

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
/// the *unevaluated* type expression `PickType<TBool::True, TNat::AsType, TBool::AsType>`!
fn accepts_picked<X: OfType<PickType<TBool::True, TNat::AsType, TBool::AsType>>>() {}

#[test]
fn large_elimination_conversion_works() {
    accepts_picked::<TNat::lit!(7)>();
}
```

---

## 5. Termination: Recursor-First Recursion + Structural Checks

Every top-level parameter-`match` `zfn` is classified by the macro into one of four **recursion strategies** — there is no general structural recursion:

| `RecStrategy` | When selected | Emitted eliminator | Self-calls |
|---|---|---|---|
| **`None`** | 0 self-calls | `Dom::Elim::Rec<Matcher>` (or `large::Elim`) | 0 (`IH_*` untouched) |
| **`PureIh`** | Fixed extra args, depth `== 1` | `Dom::Elim::Rec<Matcher>` | Statically verified 1-step structural descent (`Add<Succ<K>, M> ↦ Succ<Add<K, M>>` reduces symbolically for generic `K`) |
| **`PiMotive`** | Changing extra args, depth `== 1` | `Dom::Elim::Rec<OuterMatcher>` with a synthesized `_pi_motive` signature | 0 (every self-call becomes `_pi_motive::App<Fixed..., IH_Child, NewArgs...>`) |
| **`BelowBRec`** | Depth `>= 2` **or** any non-structural arg | `Dom::below::BRecMatcher<StepImpl>` (Lean 4 `Nat.below`-style course-of-values) | 0 (every self-call becomes a `BelowPairProj` / `BelowLookup` projection) |

Because `BelowBRec` stores answers only for **structurally smaller sub-terms**, a growing or sideways recursive call is rejected **at definition time** by `rustc` with `E0277` — no call sites required:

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

Recursive `zenum`s also emit a `pub mod below` module 1-to-1 with Lean 4's `Nat.below` / `brecOn.go` / `brecOn`, supporting linear (`HalfCeil`), branching (`TreeGrandchildSum`), and 2-step large elimination (`FibType<N>: Type` via `LargeBelow`).

### Example: Valid Mutual Recursion (Passes the Structural Checks!)

```rust,compiles
du_t3::program! {
    use zfn TBool::{Not};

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
```

Both `IsEven -> IsOdd -> IsEven` and `IsOdd -> IsEven -> IsOdd` strictly descend on `N` at every step, so `cargo-du-t3`'s Lee–Jones–Ben-Amram Size-Change Termination pass (which still covers kept self-calls and mutual-recursion cycles) accepts them immediately. (Unfinished `?name` holes are also skipped by the call graph so you can refine recursive functions iteratively.)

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

// Fails with E0277: `NotDisplay: core::fmt::Display` is not satisfied!
type Bad = KeepDisplay<NotDisplay, TBool::True>;
```