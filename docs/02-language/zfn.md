# Functions & Compute Blocks (`zfn`)

Type-level computation in `du-t3` is written with **`zfn`** (standalone or attached to a domain via `impl Dom { ... }`) and **`{ let ...; ... }` compute blocks**. Every `zfn` is evaluated by `rustc`'s trait solver and verified for termination by `cargo-du-t3`'s Size-Change Termination pass.

---

## 1. Standalone `zfn` & `where` Clauses

A `zfn` declares a total type-level function with a `<...>` parameter telescope, a return bound `: RetBound`, and an optional `where` clause:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Standalone unary function.
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<N, N>
    }

    /// Function with an `IsDefEq` precondition in its `where` clause.
    zfn SameSum<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait
    where
        A: IsDefEq<B>,
    {
        TNat::Add::Call<A, B>
    }

    /// Mixing ordinary Rust trait bounds with DTT parameters.
    zfn KeepDisplay<T: ::core::fmt::Display, B: TBool::AsTrait>: TBool::AsTrait {
        TBool::Not::Call<B>
    }
}

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

#[test]
fn standalone_zfns_evaluate() {
    assert_defeq::<Double::Call<TNat::lit!(4)>, TNat::lit!(8)>();
    assert_defeq::<SameSum::Call<TNat::lit!(3), TNat::Add::Call<TNat::lit!(1), TNat::lit!(2)>>, TNat::lit!(6)>();
    assert_defeq::<KeepDisplay::Call<String, TBool::True>, TBool::False>();
}
```

### Calling a `zfn`: `Call`, `App`, `CanCall`, `AsTerm`

Every `zfn Name<Args...>: RetBound` exports four items:
- **`Name::Call<Args...>`** — the **evaluated** result (`<App<Args...> as Eval>::__DttEvalOut`). Use `Call` in expression positions, return types, and `type` aliases.
- **`Name::App<Args...>`** — the **unevaluated** expression carrier (`impl Expr + Eval`). Use `App` in `where` bounds like `ShapeNumel::App<S1>: IsDefEq<ShapeNumel::App<S2>>`.
- **`Name::CanCall<Args...>`** — the public call-site judgement trait (`impl<...> CanCall<Args...> for ()`). Add `(): Name::CanCall<Args...>` to generic plain-Rust functions that invoke `Name::Call<Args...>` over abstract type parameters.
- **`Name::AsTerm`** — zero-generic function handle used when attaching `Name` to a `decl zfn` Pi signature (see [Pi Signatures & Attachments](pi-and-attachments.md)).

---

## 2. Associated `zfn`s Inside `impl Dom { ... }`

Attach operations directly to a `zenum` or `zstruct` declared in the same `du_t3::program!` block. The `Self` receiver parameter expands to `__Self: Dom::AsTrait<...>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    /// Strictly positive Peano natural numbers (`>= 1`, from `examples/tensor`).
    zenum Size {
        One,
        Succ<S: Size::AsTrait>,
    }

    impl Size {
        /// Addition on positive sizes: `1 + other = Succ<other>`, `(s + 1) + other = Succ<s + other>`.
        zfn Add<Self, Other: Size::AsTrait>: Size::AsTrait {
            use Size::intro::*;
            match Self {
                One => Succ<Other>,
                Succ<S: Size::AsTrait> => Succ<Add::Call<S, Other>>,
            }
        }

        /// Multiplication on positive sizes.
        zfn Mul<Self, Other: Size::AsTrait>: Size::AsTrait {
            use Size::intro::*;
            match Self {
                One => Other,
                Succ<S: Size::AsTrait> => Add::Call<Other, Mul::Call<S, Other>>,
            }
        }

        /// Nested match: `Self <= Other` as a compile-time `TBool`.
        zfn Le<Self, Other: Size::AsTrait>: TBool::AsTrait {
            use Size::intro::*;
            match Self {
                One => TBool::True,
                Succ<S: Size::AsTrait> => match Other {
                    One => TBool::False,
                    Succ<O: Size::AsTrait> => Le::Call<S, O>,
                },
            }
        }
    }
}
```

### Telescope Order on Associated `zfn`s

When calling an associated `zfn` (`Dom::Op::Call<...>`), arguments follow a predictable order:
1. Domain lifetimes (`'a...`)
2. Domain `: Type` parameters
3. Operation `: Type` parameters
4. Term parameters (including `Self` in its declared position)

Examples from `du_t3::std`:
- `TNat::Add::Call<A, B>` (no `: Type` params)
- `TList::Append::Call<T, L1, L2>` (domain param `T`, then `Self = L1`, then `L2`)
- `TList::Map::Call<T, U, F, L>` (domain param `T`, op param `U`, then `F`, then `Self = L`)

---

## 3. Compute Blocks (`{ let ...; ... }`)

Any `zfn` body or `match` arm can open a compute block with one or more sequential `let Name: Bound = Expr;` bindings before any tail expression (`match`, inline `zstruct` literal, constructor, call, or `?hole`).

### Example A — Chaining Intermediate Computations

```rust,compiles
du_t3::program! {
    zfn QuadruplePlusOne<N: TNat::AsTrait>: TNat::AsTrait {
        let Twice: TNat::AsTrait = TNat::Add::Call<N, N>;
        let FourTimes: TNat::AsTrait = TNat::Add::Call<Twice, Twice>;
        TNat::Succ<FourTimes>
    }
}
```

### Example B — Inferred `match` Directly Over a `let` Binding

A tail `match` inside a compute block can even **infer its scrutinee domain** from an earlier `let`'s declared bound:

```rust,compiles
du_t3::program! {
    zenum Mode { Fast, Safe }

    zfn FlipOnce<M: Mode::AsTrait>: Mode::AsTrait {
        match M {
            Mode::Fast => Mode::Safe,
            Mode::Safe => Mode::Fast,
        }
    }

    zfn FlipTwice<M: Mode::AsTrait>: Mode::AsTrait {
        let Once: Mode::AsTrait = FlipOnce::Call<M>;
        // `Once` is an in-scope variable bounded by `Mode::AsTrait`, so `as Mode::AsTrait` is optional!
        match Once {
            Mode::Fast => Mode::Safe,
            Mode::Safe => Mode::Fast,
        }
    }
}
```

### Example C — Computing a `zstruct` Witness Inside a `match` Arm

In `examples/registry/src/kind.rs`, every arm of `ColKind::Repr` opens a compute block to call `WrapType` once and project its fields (`NullTy::Ty`, `NullTy::IS_NULLABLE`, `NullTy::format_value`) into the returned `ColRepr` literal:

```rust,compiles
ColKind::Int => {
    let NullTy: NullableType::AsTrait = WrapType::Call<i64, Nullable>;
    ColRepr::AsTrait {
        type Kind = ColKind::Int;
        type Nullable = Nullable;
        type CellTy = NullTy::Ty;
        const KIND_TAG: &'static str = "Int";
        const IS_NULLABLE: bool = NullTy::IS_NULLABLE;
        fn format_value(cell: &Self::CellTy) -> String {
            NullTy::format_value(cell)
        }
    }
}
```

Every `let` checks `Expr: Bound` directly at definition time, preventing confusing downstream errors or solver recursion overflows.

---

## 4. Large Elimination (Computing `Type`s)

A `zfn` can return `: Type` directly — computing which DTT type a term inhabits from a compile-time value:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Large elimination: choose between two DTT `Type`s based on a `TBool`.
    zfn PickType<B: TBool::AsTrait, T: Type, F: Type>: Type {
        match B {
            TBool::True => T,
            TBool::False => F,
        }
    }
}

/// Because `TypeCheck<T>` checks via `IsDefEq`, a `TNat` term checks cleanly against
/// the *unevaluated* type expression `PickType::App<TBool::True, TNat::AsType, TBool::AsType>`!
fn accepts_picked<X: TypeCheck<PickType::App<TBool::True, TNat::AsType, TBool::AsType>>>() {}

#[test]
fn large_elimination_conversion_works() {
    accepts_picked::<TNat::lit!(7)>();
}
```

---

## 5. Totality & Size-Change Termination (SCT)

Under `cargo-du-t3`, every `zfn` — including **mutually recursive** groups — is verified for termination at **definition time** using Lee–Jones–Ben-Amram Size-Change Termination:

- Unpacking a constructor field in `match` (`TNat::Succ<K>`, `TVec::VCons<..., Tail>`, `TFin::FSucc<Prev>`) records a strict structural descent (`K < N`, `Tail < V`, `Prev < Ix`).
- Every idempotent cycle in the inter-procedural call graph must strictly decrease along at least one parameter.

### Example: Valid Mutual Recursion (Passes SCT!)

```rust,compiles
du_t3::program! {
    /// `IsEven` and `IsOdd` call each other on strictly smaller predecessor `K < N`.
    zfn IsEven<N: TNat::AsTrait>: TBool::AsTrait {
        match N {
            TNat::Zero => TBool::True,
            TNat::Succ<K: TNat::AsTrait> => IsOdd::Call<K>,
        }
    }

    zfn IsOdd<N: TNat::AsTrait>: TBool::AsTrait {
        match N {
            TNat::Zero => TBool::False,
            TNat::Succ<K: TNat::AsTrait> => IsEven::Call<K>,
        }
    }
}
```

Both `IsEven -> IsOdd -> IsEven` and `IsOdd -> IsEven -> IsOdd` strictly descend on `N` at every step, so SCT accepts them immediately. (Unfinished `?name` holes are also skipped by the SCT graph so you can refine recursive functions iteratively.)

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Wrong `let` Bound Inside a Recursive Compute Block

```rust,does_not_compile
zfn BadLetRecursive<N: TNat::AsTrait>: TNat::AsTrait {
    {
        let S: Mode::AsTrait = Double::Call<N>;
        N
    }
}
```

`cargo du-t3 check` pinpoints the exact `let` line (and plain `rustc` reports `E0271` + `E0277` directly with **zero** `E0275` recursion overflow):

```text
error: [dtt] let binding `S` in `BadLetRecursive` expects `Mode::AsTrait`, but `Double::Call<N>` has type `TNat::AsType`
  --> src/lib.rs:14:13
   |
14 |             let S: Mode::AsTrait = Double::Call<N>;
   |             ^^^
```

### Mistake 2 — Non-Terminating Mutual Recursion (Rejected by SCT)

```rust,driver_error
zfn Ping<N: TNat::AsTrait>: TNat::AsTrait {
    Pong::Call<N>
}

zfn Pong<N: TNat::AsTrait>: TNat::AsTrait {
    Ping::Call<N>
}
```

`cargo du-t3 check` rejects the cycle proactively with the exact call-graph trace:

```text
error: [dtt] potential non-termination in `Ping`: recursive call cycle has no strictly decreasing structural parameter
 --> src/lib.rs:6:9
  |
6 |     zfn Ping<N: TNat::AsTrait>: TNat::AsTrait {
  |         ^^^^
  |
  = help: ensure every recursive call passes a strictly smaller pattern-bound subterm along some parameter
  = note: cycle: Ping -> Pong -> Ping
```

**Fix**: match on `N` and recurse on the pattern-bound predecessor `K` inside `TNat::Succ<K: TNat::AsTrait>`.

### Mistake 3 — Calling a `zfn` with an Unsatisfied `where` Precondition

```rust,does_not_compile
struct NotDisplay;

// Fails with E0277: `NotDisplay: core::fmt::Display` is not satisfied!
type Bad = KeepDisplay::Call<NotDisplay, TBool::True>;
```
