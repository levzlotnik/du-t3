# Higher-Order Functions & Pi Signatures (`decl zfn` + `impl zfn`)

To pass type-level functions as arguments to higher-order `zfn`s like `TList::Map`, `TVec::Map`, `TOption::Map`, or your own generic combinators, `du-t3` pairs **`decl zfn`** (first-class dependent Pi signatures) with **ad-hoc attachments** (`impl zfn Sig { ... } for Target;`).

---

## 1. Why Do `decl zfn` Pi Signatures Exist?

If you come from Lean 4, Agda, Idris, or Haskell, your first question is probably:
> *"Why can't I pass `Double` straight into `TList::Map` without declaring a `decl zfn` signature and writing an attachment?"*

There are **two structural reasons** baked into running a dependent type theory on **stable Rust with zero custom type checker**:

1. **Localized single-block proc-macro translation**: `du_t3::program!` is a normal Rust proc-macro. When expanding `TList::Map`, it sees **only the tokens inside that `program! { ... }` block** — it cannot inspect `Double`'s signature in another file or upstream crate, nor can it run a global structural unification pass over all `zfn`s.
2. **Rust's nominal trait system**: In Rust, you cannot bound a generic parameter `F` by a structural function arrow `(x: A) -> B`. Every bound on `F` must name a **concrete nominal trait** (such as `TFn::Value<A, B>` or `NatOp::Value`).

### Why Decoupling (`zfn` + `decl zfn` + `impl zfn ... for ...;`) Is Actually Better

Instead of forcing you to pick one signature when you define a `zfn`, `du-t3` **completely decouples function definitions from Pi signatures**:

```mermaid
flowchart LR
    fn["Standalone <code>zfn</code><br/><code>Double</code> · <code>TNat::Add</code><br/>(knows nothing about Pi signatures)"]
    a1["<code>impl zfn NatOp {} for Double&lt;X&gt;;</code>"]
    a2["<code>impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double&lt;X&gt;;</code>"]
    a3["<code>impl zfn TFn { ... } &lt;N&gt; for AddOne = TNat::Add&lt;1, N&gt;;</code><br/>(partial application!)"]
    s1["<code>decl zfn NatOp</code>"]
    s2["<code>decl zfn TFn</code>"]

    fn --> a1 --> s1
    fn --> a2 --> s2
    fn --> a3 --> s2
```

- One standalone `zfn` (`Double`) can be attached to **multiple different Pi signatures** (`NatOp`, `TFn`, a downstream crate's custom signature) without ever modifying `Double`.
- Any **upstream crate's `zfn`** (like `du_t3::std::TNat::Add` or `TBool::Not`) can be attached to your local `decl zfn` signature — even **partially applied** with a minted adapter name (`AddOne`).
- Every attachment emits `impl Sig::Interface<TArgs...> for Target__Lambda` (or for the minted adapter struct when `for Adapter = Expr` is used), whose `Apply` GAT is bounded by the `Sig::intro::__Arg_k` argument carriers and `Dtt::Evaluator: Sig::intro::__ApplyWhere<...>` — checking the return bound (including dependent codomains) immediately at definition time.

---

## 2. Declaring Pi Signatures (`decl zfn`)

```text
decl zfn Name { ['a...,] TArgs... } [: <Indices...>] <IArgs...> -> Ret [where ...];
```

- The `{ TArgs... }` telescope binds the signature's **uniform parameters** (`: Type` type parameters become `Sig::AsType<...>` / `Sig::Value<...>` arguments).
- The optional `: <Indices...>` clause (mirroring `zenum`) declares **varying indices** as associated types on `Sig::Interface` / `Sig::Intro`.
- The `<IArgs...>` telescope binds the **term inputs** supplied at every application.
- `Ret` is the (possibly dependent) return bound.

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TPair, TVec};

du_t3::program! {
    /// 1. Monomorphic unary endomorphism on `TNat` (0 `: Type` params, 1 term param).
    decl zfn NatOp {} <N: TNat::Value> -> TNat::Value;

    /// 2. Polymorphic unary function (identical to `du_t3::std::TFn`).
    decl zfn PolyFn { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;

    /// 3. Dependent Pi signature: return type is the large-eliminated family `Fam<N>`.
    decl zfn DepPi {} <N: TNat::Value> -> OfType<Fam<N>>;

    /// 4. Dependent indexed codomain: `Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    decl zfn AppendSig { T: Type } <V1: TVec::Value<T>, V2: TVec::Value<T>>
        -> TVec::Value<T, N = TNat::Add<V1::N, V2::N>>;

    /// 5. Indexed Pi signature (optional `: <Indices...>`, mirroring `zenum`).
    decl zfn ZipPi { T: Type, U: Type }: <N: TNat::Value> <V2: TVec::Value<U, N = N>>
        -> TVec::Value<TPair::AsType<T, U>, N = N>;
}
```

(`Fam<N>` in example 3 is any large-eliminating `zfn ...: Type`; see [Functions & Compute Blocks](zfn.md#4-large-elimination-computing-types).)

Calling a first-class function uses three handles:

| Handle | Shape | Role |
|---|---|---|
| **`Sig::Lambda<TArgs..., Handle>`** | zero-sized token | wraps an adapter handle (`Double__Lambda`, or a named adapter like `AddOne`) into a first-class function value |
| **`Sig::App<TArgs..., F, IArgs...>`** | call expression | applies `F: Sig::Value<TArgs...>` to term arguments |
| **`Sig::Value<TArgs...>`** | sealed bound | the parameter bound of higher-order `zfn`s (`F: TFn::Value<A, B>`) |

---

## 3. Attaching `zfn`s to Signatures (`impl zfn`)

```text
impl [<Lifetimes..., Params...>] zfn SigPath { TArg = Expr, ... }
    [: <Idx = Expr, ...>] [<IArgs...>] for [Adapter =] TargetExpr [where ...];
```

- **`{ TArg = Expr, ... }`** fixes each signature parameter (leading lifetimes allowed).
- **`[: <Idx = Expr, ...>]`** fixes declared indices, if any.
- **`<IArgs...>`** names the signature's term parameters explicitly (required for polymorphic / partially-applied attachments; optional otherwise — names are then inferred from the target expression).
- **`for TargetExpr`** is the `zfn` application being attached.
- **`[Adapter =]`** mints a named adapter handle (needed for partial application or attaching the same `zfn` twice with different fixed arguments).

### Example 1 — Direct Attachment & Writing a Higher-Order Combinator (`ApplyTwice`)

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use zfn TNat::Add;

    decl zfn NatOp {} <N: TNat::Value> -> TNat::Value;

    /// Higher-order `zfn`: applies any `F: NatOp::Value` twice to `X`.
    zfn ApplyTwice<F: NatOp::Value, X: TNat::Value>: TNat::Value {
        NatOp::App<F, NatOp::App<F, X>>
    }

    zfn Double<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }

    /// Attach `Double` to `NatOp` (parameter `X` inferred from `Double<X>`).
    impl zfn NatOp {} for Double<X>;
}

pub fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

#[test]
fn apply_twice_doubles_twice() {
    type Res = ApplyTwice<NatOp::Lambda<Double__Lambda>, TNat::lit!(3)>;
    assert_defeq::<Res, TNat::lit!(12)>();
}
```

### Example 2 — Attaching to `du_t3::std::TFn` for `TList::Map`, `TVec::Map`, `TOption::Map`, and `TResult::Map`

`TList::Map`, `TVec::Map`, `TOption::Map`, `TResult::Map`, and `TResult::MapErr` all accept `du_t3::std::TFn` function handles. Attachments work **monomorphically** (`X` inferred), **polymorphically** (explicit `<IArgs...>` with a leading `impl<...>` parameter), and by **named partial application** of cross-crate `zfn`s:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TFn, TList, TNat, TOption, TResult, TVec};

du_t3::program! {
    use decl zfn TFn;
    use zfn TNat::Add;
    use zfn TBool::Not;

    /// Polymorphic identity `zfn`.
    zfn PolyId<T: Type, X: OfType<T>>: OfType<T> {
        X
    }

    /// Doubles a `TNat`.
    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    /// Applies an endofunction `F: TFn<A, A>` twice.
    zfn ApplyTwice<A: Type, F: TFn::Value<A, A>, X: OfType<A>>: OfType<A> {
        TFn::App<A, A, F, TFn::App<A, A, F, X>>
    }

    /// Monomorphic attachment (`X` inferred from `Double<X>`).
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;

    /// Polymorphic attachment (`PolyId` works at any `T: Type`).
    impl<T: Type> zfn TFn { A = T, B = T } <X> for PolyId<T, X>;

    /// Named partial-application adapter (`AddOne<N> = 1 + N`).
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } <N>
        for AddOne = TNat::Add<TNat::lit!(1), N>;

    /// Named adapter wrapping cross-crate `TBool::Not`.
    impl zfn TFn { A = TBool::AsType, B = TBool::AsType } <B>
        for FlipBool = TBool::Not<B>;
}

#[test]
fn map_double_over_every_container() {
    type Dbl = TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>;
    type Inc = TFn::Lambda<TNat::AsType, TNat::AsType, AddOne>;
    type Flip = TFn::Lambda<TBool::AsType, TBool::AsType, FlipBool>;

    assert_defeq::<TFn::App<TNat::AsType, TNat::AsType, Dbl, TNat::lit!(3)>, TNat::lit!(6)>();
    assert_defeq::<ApplyTwice<TNat::AsType, Dbl, TNat::lit!(2)>, TNat::lit!(8)>();

    assert_defeq::<
        TList::Map<
            TNat::AsType,
            TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
            TNat::AsType,
            Dbl,
        >,
        TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4), TNat::lit!(6)],
    >();

    assert_defeq::<
        TOption::Map<
            TNat::AsType,
            TOption::Some<TNat::AsType, TNat::lit!(3)>,
            TNat::AsType,
            Dbl,
        >,
        TOption::Some<TNat::AsType, TNat::lit!(6)>,
    >();

    assert_defeq::<
        TResult::MapErr<
            TNat::AsType,
            TBool::AsType,
            TResult::Err<TNat::AsType, TBool::AsType, TBool::True>,
            TBool::AsType,
            Flip,
        >,
        TResult::Err<TNat::AsType, TBool::AsType, TBool::False>,
    >();
}
```

Note how the named adapters `AddOne` and `FlipBool` are used **directly** as `TFn::Lambda` handles (no `__Lambda` suffix — the adapter name already *is* the zero-generic handle), while locally-attached `zfn`s use the `Double__Lambda` convention from `use zfn` imports.

### Example 3 — Dependent & Indexed Codomains

The returned type can depend on term arguments (`DepPi`: the codomain is the large-eliminated family `Fam<N>`) or carry fixed index equations (`AppendSig`: the result length is `TNat::Add<V1::N, V2::N>`):

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    use zfn TNat::Add;

    zfn Fam<N: TNat::Value>: Type {
        match N {
            TNat::Zero => TNat::AsType,
            TNat::Succ<K: TNat::Value> => du_t3::std::TBool::AsType,
        }
    }

    zfn DepFn<N: TNat::Value>: OfType<Fam<N>> {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => du_t3::std::TBool::True,
        }
    }

    /// Dependent Pi signature with large-eliminated codomain.
    decl zfn DepPi {} <N: TNat::Value> -> OfType<Fam<N>>;

    /// Dependent indexed Pi signature: `Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    decl zfn AppendSig { T: Type } <V1: TVec::Value<T>, V2: TVec::Value<T>>
        -> TVec::Value<T, N = TNat::Add<V1::N, V2::N>>;

    /// Local monomorphic vector append on `TNat`.
    zfn NatVecAppend<
        V1: TVec::Value<TNat::AsType>,
        V2: TVec::Value<TNat::AsType>,
    >: TVec::Value<TNat::AsType, N = TNat::Add<V1::N, V2::N>> {
        use TVec::intro::*;
        match V1 as TVec::Value<TNat::AsType, N: TNat::Value = V1::N> {
            VNil<TNat::AsType> => V2,
            VCons<TNat::AsType, H: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                VCons<TNat::AsType, H, NatVecAppend<Tail, V2>>,
        }
    }

    /// Monomorphic indexed attachment.
    impl zfn AppendSig { T = TNat::AsType } for NatVecAppend<V1, V2>;

    /// Dependent codomain attachment.
    impl zfn DepPi {} for DepFn<N>;
}

#[test]
fn dependent_and_indexed_pi() {
    type DepF = DepPi::Lambda<DepFn__Lambda>;
    assert_defeq::<DepPi::App<DepF, TNat::Zero>, TNat::Zero>();
    assert_defeq::<DepPi::App<DepF, TNat::lit!(1)>, du_t3::std::TBool::True>();

    type AppMono = AppendSig::Lambda<TNat::AsType, NatVecAppend__Lambda>;
    type V1 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
    type V2 = TVec::lit![TNat::AsType; TNat::lit!(3)];
    type V123 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    assert_defeq::<AppendSig::App<TNat::AsType, AppMono, V1, V2>, V123>();
}
```

### Cross-Crate Attachments Without Repeated Bounds

Every non-indexed `decl zfn` emits blanket argument-bound carriers `intro::__Arg_k` (`Dtt::PiArg`) and a precondition carrier `intro::__ApplyWhere` (`Dtt::PiApplyWhere`) inside its module. That is why `impl<T: Type> zfn AppendSig { T = T } <V1, V2> for StdAppend = TVec::Append<T, V1, V2>;` (attaching the cross-crate `TVec::Append` through a local adapter) typechecks with **zero repeated bounds**, zero leaked `Dtt::Evaluator: ...__CanCall` constraints, and zero `macro_rules!`.

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Attaching a `zfn` with an Incompatible Return Type

Even with **zero call sites**, attaching a `Mode`-returning function to `NatOp` fails immediately on the attachment's `ReturnCheck`:

```rust,does_not_compile
zfn AlwaysFast<N: TNat::Value>: Mode::Value {
    Mode::Fast
}

impl zfn NatOp {} for AlwaysFast<N>;
```

- Under **plain `rustc`**: **`E0277`** (`the trait bound ... is not satisfied` — the adapter's return bound `Mode::Value` cannot unify with `NatOp`'s declared `TNat::Value` codomain).
- Under **`cargo du-t3 check`**: reports `call_mismatch` naming `NatOp` and `AlwaysFast`.

### Mistake 2 — Dependent Codomain Index Mismatch

Trying to attach a function that returns length `Succ<N>` to `AppendSig` (whose indexed codomain demands the exact `TNat::Add<V1::N, V2::N>` equation):

```rust,does_not_compile
zfn OneTooLong<
    V1: TVec::Value<TNat::AsType>,
    V2: TVec::Value<TNat::AsType>,
>: TVec::Value<TNat::AsType, N = TNat::Succ<TNat::Add<V1::N, V2::N>>> {
    TVec::VCons<TNat::AsType, TNat::Zero, NatVecAppend<V1, V2>>
}

impl zfn AppendSig { T = TNat::AsType } for OneTooLong<V1, V2>; // E0271: N != Succ<Add<N1, N2>>!
```

### Mistake 3 — Using Removed Legacy Syntax

Both pre-overhaul attachment spellings are rejected at macro-expansion time:

```rust,does_not_compile
zfn as NatOp Bad<N: TNat::Value>: TNat::Value { N }
```

```text
error: du_t3::program!: `zfn as Sig` has been removed; declare a standalone `zfn` and attach it with `impl<...> [Name =] Zfn<...> as Sig<TypeCell = Expr>(TermCell, ...) [where ...];`
```

and the brace-era `impl<N: TNat::Value> Double<N> as NatOp(N);` form fails with `expected the `impl Dom { ... }` body`. The blessed syntax is always:

```rust
impl zfn SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgs...>]
    for [Adapter =] TargetExpr [where ...];
```