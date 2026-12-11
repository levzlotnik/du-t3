# Functions, Pi Signatures & Attachments (`zfn` / `decl zfn`)

Computation in `du-t3` is expressed with **`zfn`** (standalone or module-attached clause functions), **`decl zfn`** (first-class dependent Pi signatures), and **ad-hoc attachments** (`impl<...> Fn<...> as Sig<...>(...);`).

---

## Standalone & Associated `zfn`

A `zfn` declares a total type-level function checked by `rustc`'s trait solver:

```rust
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Standalone function.
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<N, N>
    }

    /// Function with an explicit `where` clause (Rust traits or `IsDefEq`).
    zfn SameSum<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait
    where
        A: IsDefEq<B>,
    {
        TNat::Add::Call<A, B>
    }
}
```

### Calling a `zfn`: `Call<...>` vs. `App<...>`

Every `zfn Name<Args...>: RetBound` exports:
- **`Name::App<Args...>`** — the **unevaluated** expression carrier (`impl Expr + Eval`). Use `App` in `where` bounds like `Numel::App<S>: IsDefEq<Numel::App<S2>>` or when passing an expression around before normalization.
- **`Name::Call<Args...>`** — the **evaluated** type alias `<Name::App<Args...> as Eval>::__DttEvalOut`. Use `Call` in expression positions and `type` aliases.
- **`Name::CanCall<Args...>`** — the public call-site judgement trait (`impl<...> CanCall<Args...> for ()`).
- **`Name::AsTerm`** — zero-generic function term handle used when attaching `Name` to a `decl zfn` Pi signature.

### Associated `zfn`s inside `impl Dom { ... }`

Attach operations directly to a `zenum` or `zstruct` declared in the same `du_t3::program!` block. The `Self` parameter sugar expands to `__Self: Dom::AsTrait<...>`:

```rust
du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    impl Nat {
        zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }
    }
}
```

Telescope order on an associated `zfn`: domain lifetimes → domain type params → `Self` (or operation `: Type` params before term params, matching the declaration order).

---

## Compute Blocks (`{ let ...; ... }`)

Any `zfn` body or match arm can open a block with sequential `let` bindings before any tail expression (`match`, inline struct literal, constructor, call, or `?hole`):

```rust
zfn Quadruple<N: TNat::AsTrait>: TNat::AsTrait {
    let Twice: TNat::AsTrait = TNat::Add::Call<N, N>;
    TNat::Add::Call<Twice, Twice>
}
```

Every `let Name: Bound = Rhs;` checks `Rhs: Bound` at definition time; a mismatch fails with `E0277`/`E0271` in `rustc` and `let_bound_mismatch` in `cargo-du-t3`.

---

## First-Class Pi Signatures (`decl zfn`)

`decl zfn` declares a **first-class function type** (a dependent Pi type) so functions can be passed as arguments to higher-order `zfn`s like `TList::Map` or `TVec::Map`:

```rust
du_t3::program! {
    /// Non-dependent unary endomorphism on `TNat`.
    decl zfn NatOp<N: TNat::AsTrait>: TNat::AsTrait;

    /// Polymorphic unary function signature (the standard library's `TFn`).
    decl zfn MyFn<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;

    /// Dependent Pi signature: return bound depends on the term argument `N`!
    decl zfn DepPi<N: TNat::AsTrait>: TypeCheck<Fam::Call<N>>;
}
```

Inside `decl zfn`'s `<...>` telescope, `: Type` parameters automatically become the Pi domain's **type parameters** (`MyFn::AsType<A, B>`, `MyFn::AsTrait<A, B>`), while the remaining parameters become its **term inputs** supplied at each call site.

Calling a first-class function `F: Sig::AsTrait<TypeArgs...>` uses the exact same **`Sig::Call<TypeArgs..., F, TermArgs...>`** (and `Sig::App<TypeArgs..., F, TermArgs...>` / `Sig::CanCall<...>`) interface as a standalone `zfn`!

---

## Ad-Hoc Pi Attachments (`impl<...> Fn<...> as Sig<...>(...);`)

In `du-t3`, **functions are completely decoupled from Pi signatures**. You never lock a `zfn` to a single signature at definition time. Instead, attach *any* existing `zfn` (even from another crate!) to *any* compatible `decl zfn` signature with `impl ... as ...;`:

```rust
du_t3::program! {
    /// 1. Direct attachment: `Double::AsTerm` becomes `NatOp::Lambda<Double::AsTerm>`.
    impl<N: TNat::AsTrait> Double<N> as NatOp(N);

    /// 2. Attach the SAME function to `du_t3::std::TFn` (with an extra `where` bound).
    impl<X: TypeCheck<TNat::AsType>> Double<X> as du_t3::std::TFn<A = TNat::AsType, B = TNat::AsType>(X)
    where
        X: TNat::AsTrait;

    /// 3. Named partial application: creates a new handle `AddOne::AsTerm` fixing the first arg to `1`!
    impl<N: TNat::AsTrait> AddOne = TNat::Add<TNat::lit!(1), N> as NatOp(N);
}
```

### Passing Attached Functions

Wrap the function's `AsTerm` handle in `Sig::Lambda<TypeArgs..., Handle::AsTerm>`:

```rust
type Three = NatOp::Call<NatOp::Lambda<AddOne::AsTerm>, TNat::lit!(2)>;
type Six   = NatOp::Call<NatOp::Lambda<Double::AsTerm>, Three>;
```

### Attachment Rules

- Signature `<...>` binds each `decl zfn` type parameter as `TypeCell = Expr` (preceded by any lifetime args).
- Signature `(...)` binds each `decl zfn` term parameter as `TermCell` (shorthand for `TermCell = TermCell`) or `TermCell = Param`.
- Multiple attachments of the same `zfn` to different signatures (or different partial applications via named handles `Name = ...`) never collide — each lowers under a uniquely hashed `adapters::pi_<hash>` module.
- Return-bound mismatches (including dependent codomain mismatches) are caught immediately by `rustc` (`E0277` / `E0271`) and `cargo-du-t3` (`call_mismatch`).

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Wrong `let` Bound Inside a Compute Block

Binding a `Nat`-returning recursive call (`Double::Call<N>`) to `Mode::AsTrait`:

```rust
/// Does NOT compile: `Double::Call<N>` has type `Nat::AsType`, not `Mode::AsTrait`.
zfn BadLetRecursive<N: Nat::AsTrait>: Nat::AsTrait {
    {
        let S: Mode::AsTrait = Double::Call<N>;
        N
    }
}
```

`cargo du-t3 check` pinpoints the exact `let` line (and plain `rustc` reports `E0271` + `E0277` directly with **no** `E0275` recursion overflow):

```text
error: [dtt] let binding `S` in `BadLetRecursive` expects `Mode::AsTrait`, but `Double::Call<N>` has type `Nat::AsType`
  --> src/lib.rs:14:13
   |
14 |             let S: Mode::AsTrait = Double::Call<N>;
   |             ^^^

error: aborting due to 1 previous error
```

### Mistake 2 — Non-Terminating Recursion (Caught by SCT at Definition Time)

Two mutually recursive `zfn`s passing `N` unchanged instead of unpacking a strictly smaller subterm:

```rust
/// Does NOT pass `cargo du-t3 check`: `Ping -> Pong -> Ping` never descends on `N`.
zfn Ping<N: Nat::AsTrait>: Nat::AsTrait {
    Pong::Call<N>
}

zfn Pong<N: Nat::AsTrait>: Nat::AsTrait {
    Ping::Call<N>
}
```

`cargo du-t3 check` rejects the cycle proactively with the exact call-graph trace:

```text
error: [dtt] potential non-termination in `Ping`: recursive call cycle has no strictly decreasing structural parameter
 --> src/lib.rs:6:9
  |
6 |     zfn Ping<N: Nat::AsTrait>: Nat::AsTrait {
  |         ^^^^
  |
  = help: ensure every recursive call passes a strictly smaller pattern-bound subterm along some parameter
  = note: cycle: Ping -> Pong -> Ping

error: [dtt] potential non-termination in `Pong`: recursive call cycle has no strictly decreasing structural parameter
  --> src/lib.rs:10:9
   |
10 |     zfn Pong<N: Nat::AsTrait>: Nat::AsTrait {
   |         ^^^^
   |
   = help: ensure every recursive call passes a strictly smaller pattern-bound subterm along some parameter
   = note: cycle: Pong -> Ping -> Pong

error: aborting due to 2 previous errors
```

**Fix**: match on `N` and recurse on the pattern-bound predecessor `K` inside `Nat::Succ<K: Nat::AsTrait>`.

### Mistake 3 — Attaching a `zfn` with an Incompatible Return Type

Even with **zero call sites**, attaching a `Mode`-returning function to `NatOp` fails immediately on `NatOp::ReturnCheck`:

```rust
/// Does NOT compile: `AlwaysFast` returns `Mode::AsTrait`, but `NatOp` requires `Nat::AsTrait`.
zfn AlwaysFast<N: Nat::AsTrait>: Mode::AsTrait {
    Mode::Fast
}
impl<N: Nat::AsTrait> AlwaysFast<N> as NatOp(N);
```

- Under **plain `rustc`**: **`E0277`** (`the trait bound Mode::Fast: Nat::AsTrait is not satisfied` on `NatOp::ReturnCheck`).
- Under **`cargo du-t3 check`**: reports `call_mismatch` naming `NatOp` and `AlwaysFast`.

### Mistake 4 — Using Legacy `zfn as Sig` Syntax

```rust
/// Does NOT compile: `zfn as Sig` was replaced by ad-hoc `impl ... as Sig;` attachments.
zfn as NatOp Bad<N: Nat::AsTrait>: Nat::AsTrait { N }
```

`du_t3::program!` emits a spanned migration diagnostic:

```text
error: du_t3::program!: `zfn as Sig` has been removed; declare a standalone `zfn` and attach it with `impl<...> [Name =] Zfn<...> as Sig<TypeCell = Expr>(TermCell, ...) [where ...];`
```
