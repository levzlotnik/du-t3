# Higher-Order Functions & Pi Signatures (`decl zfn`)

To pass type-level functions as arguments to higher-order `zfn`s like `TList::Map`, `TVec::Map`, `TOption::Map`, or your own generic combinators, `du-t3` pairs **`decl zfn`** (first-class dependent Pi signatures) with **ad-hoc attachments** (`impl<...> Fn<...> as Sig<...>(...);`).

---

## 1. Why Do `decl zfn` Pi Signatures Exist?

If you come from Lean 4, Agda, Idris, or Haskell, your first question is probably:
> *"Why can't I pass `Double` straight into `TList::Map` without declaring a `decl zfn` signature and writing `impl ... as ...;`?"*

There are **two structural reasons** baked into running a dependent type theory on **stable Rust with zero custom type checker**:

1. **Localized single-block proc-macro translation**: `du_t3::program!` is a normal Rust proc-macro. When expanding `TList::Map`, it sees **only the tokens inside that `program! { ... }` block** — it cannot inspect `Double`'s signature in another file or upstream crate, nor can it run a global structural unification pass over all `zfn`s.
2. **Rust's nominal trait system**: In Rust, you cannot bound a generic parameter `F` by a structural function arrow `(x: A) -> B`. Every bound on `F` must name a **concrete nominal trait** (such as `TFn::AsTrait<A, B>` or `NatOp::AsTrait`).

### Why Decoupling (`zfn` + `decl zfn` + `impl ... as ...;`) Is Actually Better

Instead of forcing you to pick one signature when you define a `zfn`, `du-t3` **completely decouples function definitions from Pi signatures**:

```mermaid
flowchart LR
    fn["Standalone <code>zfn</code><br/><code>Double</code> · <code>TNat::Add</code><br/>(knows nothing about Pi signatures)"]
    a1["<code>impl Double as NatOp</code>"]
    a2["<code>impl Double as TFn&lt;TNat, TNat&gt;</code>"]
    a3["<code>impl AddOne = TNat::Add&lt;1, N&gt; as NatOp</code><br/>(partial application!)"]
    s1["<code>decl zfn NatOp</code>"]
    s2["<code>decl zfn TFn&lt;A, B&gt;</code>"]

    fn --> a1 --> s1
    fn --> a2 --> s2
    fn --> a3 --> s1
```

- One standalone `zfn` (`Double`) can be attached to **multiple different Pi signatures** (`NatOp`, `TFn`, a downstream crate's custom signature) without ever modifying `Double`.
- Any **upstream crate's `zfn`** (like `du_t3::std::TNat::Add`) can be attached to your local `decl zfn` signature — even **partially applied**!
- Every attachment lowers into a collision-free hashed module (`adapters::pi_<hash>`) and checks its return bound (including dependent codomains) immediately at definition time.

---

## 2. Declaring Pi Signatures (`decl zfn`)

Inside `decl zfn`'s single `<...>` telescope:
- Parameters bounded by **`: Type`** automatically become the Pi domain's **type parameters** (`Sig::AsType<TypeParams...>`, `Sig::AsTrait<TypeParams...>`).
- All remaining parameters become its **term inputs** supplied at each call site.

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// 1. Monomorphic unary endomorphism on `TNat` (0 `: Type` params, 1 term param).
    decl zfn NatOp<N: TNat::AsTrait>: TNat::AsTrait;

    /// 2. Binary operation on `TNat` (0 `: Type` params, 2 term params).
    decl zfn NatBinOp<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait;

    /// 3. Polymorphic unary function (identical to `du_t3::std::TFn`).
    decl zfn PolyFn<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;

    /// 4. Dependent Pi signature: return length depends on the term argument `N`!
    decl zfn VecBuilder<T: Type, N: TNat::AsTrait>: TVec::AsTrait<T, N = N>;
}
```

Calling a first-class function `F: Sig::AsTrait<TypeArgs...>` uses the exact same **`Sig::Call<TypeArgs..., F, TermArgs...>`** (and `Sig::App` / `Sig::CanCall`) shape as a standalone `zfn`.

---

## 3. Leading Worked Examples of Ad-Hoc Attachments

### Example 1 — Direct Attachment & Writing a Higher-Order Combinator (`ApplyTwice`)

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    decl zfn NatOp<N: TNat::AsTrait>: TNat::AsTrait;

    /// Higher-order `zfn`: applies any `F: NatOp::AsTrait` twice to `X`.
    zfn ApplyTwice<F: NatOp::AsTrait, X: TNat::AsTrait>: TNat::AsTrait {
        NatOp::Call<F, NatOp::Call<F, X>>
    }

    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<N, N>
    }

    /// Attach `Double` to `NatOp`.
    impl<N: TNat::AsTrait> Double<N> as NatOp(N);
}

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

#[test]
fn apply_twice_doubles_twice() {
    type Res = ApplyTwice::Call<NatOp::Lambda<Double::AsTerm>, TNat::lit!(3)>;
    assert_defeq::<Res, TNat::lit!(12)>();
}
```

### Example 2 — Attaching the Same `zfn` to `du_t3::std::TFn` for `TList::Map` & `TVec::Map`

`TList::Map`, `TVec::Map`, `TOption::Map`, and `TResult::Map` all accept `du_t3::std::TFn`. Attach `Double` to `TFn` (passing `where X: TNat::AsTrait` to bridge `TypeCheck<TNat::AsType>` into `Double`'s domain bound):

```rust,compiles
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat, TVec};

du_t3::program! {
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<N, N>
    }

    impl<X: TypeCheck<TNat::AsType>> Double<X>
        as TFn<A = TNat::AsType, B = TNat::AsType>(X)
    where
        X: TNat::AsTrait;
}

#[test]
fn map_double_over_list_and_vec() {
    type DoubleFn = TFn::Lambda<TNat::AsType, TNat::AsType, Double::AsTerm>;

    type InputList = TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    type DoubledList = TList::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, InputList>;
    assert_defeq::<
        DoubledList,
        TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4), TNat::lit!(6)],
    >();

    type InputVec = TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(5)];
    type DoubledVec = TVec::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, InputVec>;
    assert_defeq::<
        DoubledVec,
        TVec::lit![TNat::AsType; TNat::lit!(4), TNat::lit!(10)],
    >();
}
```

### Example 3 — Named Partial Application & Cross-Crate Attachment

You can attach an **upstream** function like `du_t3::std::TNat::Add` or `TNat::Mul` directly to your own signature by fixing one argument and minting a fresh named handle (`AddOne`, `MulByThree`):

```rust,compiles
du_t3::program! {
    /// Fix the first argument of `TNat::Add` to `1` -> mints `AddOne::AsTerm`.
    impl<N: TNat::AsTrait> AddOne = TNat::Add<TNat::lit!(1), N> as NatOp(N);

    /// Fix the first argument of `TNat::Mul` to `3` -> mints `MulByThree::AsTerm`.
    impl<N: TNat::AsTrait> MulByThree = TNat::Mul<TNat::lit!(3), N> as NatOp(N);
}

#[test]
fn partially_applied_upstream_functions() {
    type PlusTwo = ApplyTwice::Call<NatOp::Lambda<AddOne::AsTerm>, TNat::lit!(4)>;
    assert_defeq::<PlusTwo, TNat::lit!(6)>();

    type TimesNine = ApplyTwice::Call<NatOp::Lambda<MulByThree::AsTerm>, TNat::lit!(2)>;
    assert_defeq::<TimesNine, TNat::lit!(18)>();
}
```

### Example 4 — True Dependent Pi Signature (Return Index Depends on Term Input `N`)

In `VecBuilder`, the returned `TVec`'s length index `N` depends directly on the term argument `N`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Dependent Pi: given `N: TNat`, must return a `TVec` of exact length `N`.
    decl zfn ZeroVecBuilder<N: TNat::AsTrait>: TVec::AsTrait<TNat::AsType, N = N>;

    zfn Zeros<N: TNat::AsTrait>: TVec::AsTrait<TNat::AsType, N = N> {
        match N {
            TNat::Zero => TVec::VNil<TNat::AsType>,
            TNat::Succ<K: TNat::AsTrait> =>
                TVec::VCons<TNat::AsType, TNat::Zero, Zeros::Call<K>>,
        }
    }

    impl<N: TNat::AsTrait> Zeros<N> as ZeroVecBuilder(N);

    /// Higher-order function accepting any `ZeroVecBuilder` and calling it at `N = 3`.
    zfn BuildThree<B: ZeroVecBuilder::AsTrait>: TVec::AsTrait<TNat::AsType, N = TNat::lit!(3)> {
        ZeroVecBuilder::Call<B, TNat::lit!(3)>
    }
}
```

---

## 4. Attachment Syntax Rules Reference

```text
impl<Params...> [HandleName =] TargetZfn<TargetArgs...>
    as SigPath<Lifetimes..., TypeCell = Expr, ...>(TermCell [= Param], ...)
[where ...];
```

- **Signature `<...>`** binds each `decl zfn` `: Type` parameter as `TypeCell = Expr` (preceded by any lifetime arguments).
- **Signature `(...)`** binds each `decl zfn` term parameter as `TermCell` (shorthand for `TermCell = TermCell`) or `TermCell = Param`.
- **Omit `HandleName =`** when attaching `TargetZfn::AsTerm` directly; **include `HandleName =`** when partially applying or attaching the same `TargetZfn` twice to the same signature with different fixed arguments.

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Attaching a `zfn` with an Incompatible Return Type

Even with **zero call sites**, attaching a `Mode`-returning function to `NatOp` fails immediately on `NatOp::ReturnCheck`:

```rust,does_not_compile
zfn AlwaysFast<N: TNat::AsTrait>: Mode::AsTrait {
    Mode::Fast
}

impl<N: TNat::AsTrait> AlwaysFast<N> as NatOp(N);
```

- Under **plain `rustc`**: **`E0277`** (`the trait bound Mode::Fast: TNat::AsTrait is not satisfied`).
- Under **`cargo du-t3 check`**: reports `call_mismatch` naming `NatOp` and `AlwaysFast`.

### Mistake 2 — Dependent Codomain Index Mismatch

Trying to attach a function that returns length `Succ<N>` to `ZeroVecBuilder` (which demands length `N`):

```rust,does_not_compile
zfn OneTooMany<N: TNat::AsTrait>: TVec::AsTrait<TNat::AsType, N = TNat::Succ<N>> {
    TVec::VCons<TNat::AsType, TNat::Zero, Zeros::Call<N>>
}

impl<N: TNat::AsTrait> OneTooMany<N> as ZeroVecBuilder(N); // E0271: N != Succ<N>!
```

### Mistake 3 — Using Removed Legacy `zfn as Sig` Syntax

```rust,does_not_compile
zfn as NatOp Bad<N: TNat::AsTrait>: TNat::AsTrait { N }
```

`du_t3::program!` emits a spanned migration error directing you to `impl<...> [Name =] Zfn<...> as Sig<...>(...);`.
