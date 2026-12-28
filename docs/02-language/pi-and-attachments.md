# Higher-Order Functions & Pi Signatures (`decl zfn` + `impl zfn`)

To pass type-level functions as arguments to higher-order `zfn`s like `TList::Map`, `TVec::Map`, `TOption::Map`, or your own generic combinators, `du-t3` pairs **`decl zfn`** (first-class dependent Pi signatures) with **Pi attachments** (`impl zfn Sig { ... } for Target;`).

---

## 1. Why Do `decl zfn` Pi Signatures Exist?

If you come from Lean 4, Agda, Idris, or Haskell, your first question is probably:
> *"Why can't I pass `Double` straight into `TList::Map` without declaring a `decl zfn` signature and writing an attachment?"*

There are **two structural reasons** baked into running a dependent type theory on **stable Rust with no custom type checker**:

1. **Localized single-block proc-macro translation**: `du_t3::program!` is a normal Rust proc-macro. When expanding `TList::Map`, it sees **only the tokens inside that `program! { ... }` block**. It cannot inspect `Double`'s signature in another file or upstream crate, nor can it run a global structural unification pass over all `zfn`s.
2. **Rust's nominal trait system**: In Rust, you cannot bound a generic parameter `F` by a structural function arrow `(x: A) -> B`. Every bound on `F` must name a **concrete nominal trait** (such as `TFn::Value<A, B>` or `NatOp::Value`).

### Why Signatures Are Separate from Functions

The trade-off is straightforward: you write one extra attachment line (`impl zfn ... for ...;`) to pass a `zfn` into a higher-order combinator, rather than passing the `zfn` by name directly. In return, function definitions stay decoupled from Pi signatures:

```mermaid
flowchart LR
    fn["Standalone <code>zfn</code><br/><code>Double</code> · <code>TNat::Add</code><br/>(knows nothing about Pi signatures)"]
    a1["<code>impl zfn NatOp {} for Double&lt;X&gt;;</code>"]
    a2["<code>impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double&lt;X&gt;;</code>"]
    a3["<code>impl zfn TFn { ... } for AddOne&lt;N&gt;;</code><br/>(via a 1-line local <code>zfn AddOne</code>)"]
    s1["<code>decl zfn NatOp</code>"]
    s2["<code>decl zfn TFn</code>"]

    fn --> a1 --> s1
    fn --> a2 --> s2
    fn --> a3 --> s2
```

- One standalone `zfn` (`Double`) can be attached to **multiple different Pi signatures** (`NatOp`, `TFn`, or a downstream crate's custom signature) without modifying `Double`.
- Any **upstream crate's `zfn`** (like `du_t3::std::TVec::Append` or `TBool::Not`) can be attached directly to your local `decl zfn` signature, or wrapped in a 1-line local `zfn` (`AddOne`, `FlipBool`) for partial application or attaching to an upstream signature like `TFn`.
- Every attachment requires at least one of the signature or the target to be declared in the current `du_t3::program!` block, and checks the return bound (including dependent return types) immediately at definition time.

---

## 2. Declaring Pi Signatures (`decl zfn`)

```text
decl zfn Name { ['a...,] TArgs... } [: <Indices...>] <IArgs...> -> Ret [where ...];
```

- `{ TArgs... }` declares the signature's **uniform parameters** (`: Type` parameters become `Sig::AsType<...>` / `Sig::Value<...>` arguments).
- Optional `: <Indices...>` (mirroring `zenum`) declares **varying indices** as associated types on the signature.
- `<IArgs...>` declares the **value arguments** supplied at every call site.
- `Ret` is the (possibly dependent) return bound.

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat, TPair, TVec};

du_t3::program! {
    extern { TNat::Add, TVec::Zip } is zfn;

    zfn Fam<N: TNat::Value>: Type {
        match N {
            TNat::Zero => TNat::AsType,
            TNat::Succ<K: TNat::Value> => TBool::AsType,
        }
    }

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

    /// Local 2-element zip function to witness `ZipPi` at `N = 2`.
    zfn ZipTwo<V2: TVec::Value<TNat::AsType, N = TNat::lit!(2)>>:
        TVec::Value<TPair::AsType<TNat::AsType, TNat::AsType>, N = TNat::lit!(2)>
    {
        TVec::Zip<
            TNat::AsType,
            TNat::AsType,
            V2,
            TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
        >
    }
}

/// Indexed `decl zfn` signatures (`: <Indices...>`) attach by implementing
/// `Sig::Interface` directly on `Target__Lambda` (non-indexed signatures use `impl zfn`).
impl ZipPi::Interface<TNat::AsType, TNat::AsType> for ZipTwo__Lambda {
    type N = TNat::lit!(2);
    type Apply<V2: TVec::Value<TNat::AsType, N: IsDefEq<Self::N>>> = ZipTwo<V2>;
}

#[test]
fn indexed_zip_pi_evaluates() {
    type V2 = TVec::lit![TNat::AsType; TNat::lit!(10), TNat::lit!(20)];
    type F = ZipPi::Lambda<TNat::AsType, TNat::AsType, ZipTwo__Lambda>;
    type Zipped = ZipPi::App<TNat::AsType, TNat::AsType, F, V2>;
    type First = TVec::Head<TPair::AsType<TNat::AsType, TNat::AsType>, TNat::lit!(1), Zipped>;
    assert_defeq::<TPair::Fst<TNat::AsType, TNat::AsType, First>, TNat::lit!(1)>();
    assert_defeq::<TPair::Snd<TNat::AsType, TNat::AsType, First>, TNat::lit!(10)>();
}
```

(`Fam<N>` in example 3 is a large-eliminating `zfn ...: Type`; see [Functions & Compute Blocks](zfn.md#4-large-elimination-computing-types).)

Calling a first-class function uses three handles:

| Handle | Shape | Role |
|---|---|---|
| **`Sig::Lambda<TArgs..., Handle>`** | zero-sized token | wraps a function lambda handle (`Double__Lambda`, `AddOne__Lambda`) into a first-class function value |
| **`Sig::App<TArgs..., F, IArgs...>`** | call expression | applies `F: Sig::Value<TArgs...>` to term arguments |
| **`Sig::Value<TArgs...>`** | sealed bound | the parameter bound of higher-order `zfn`s (`F: TFn::Value<A, B>`) |

---

## 3. Attaching `zfn`s to Signatures (`impl zfn`)

```text
impl [<Lifetimes..., Params...>] zfn SigPath { TArg = Expr, ... }
    [<IArgs...>] for TargetExpr [where ...];
```

- **`{ TArg = Expr, ... }`** fixes each signature parameter (leading lifetimes allowed).
- **`<IArgs...>`** names the signature's term parameters explicitly (required for polymorphic attachments; optional otherwise, when names are inferred from the target expression).
- **`for TargetExpr`** is the `zfn` application being attached (attaching to `Target__Lambda`).
- **Locality rule**: at least one of `SigPath` (a `decl zfn`) or `TargetExpr`'s head (a `zfn` or `zenum` constructor) must be declared in the current `du_t3::program!` block. For partial application or attaching an upstream `zfn` to an upstream signature, write a 1-line local `zfn` in the current block and attach it.

### Example 1 — Direct Attachment & Writing a Higher-Order Combinator (`ApplyTwice`)

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use TNat::Add is zfn;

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
    extern TFn is decl zfn;
    extern { TNat::Add, TBool::Not } is zfn;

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

    /// Local partial-application `zfn` (`AddOne<N> = 1 + N`).
    zfn AddOne<N: TNat::Value>: TNat::Value {
        TNat::Add<TNat::lit!(1), N>
    }

    /// Local wrapper around cross-crate `TBool::Not`.
    zfn FlipBool<B: TBool::Value>: TBool::Value {
        TBool::Not<B>
    }

    /// Monomorphic attachment (`X` inferred from `Double<X>`).
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;

    /// Polymorphic attachment (`PolyId` works at any `T: Type`).
    impl<T: Type> zfn TFn { A = T, B = T } <X> for PolyId<T, X>;

    /// Attach local `AddOne` and `FlipBool` to `TFn`.
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for AddOne<N>;
    impl zfn TFn { A = TBool::AsType, B = TBool::AsType } for FlipBool<B>;
}

#[test]
fn map_double_over_every_container() {
    type Dbl = TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>;
    type Inc = TFn::Lambda<TNat::AsType, TNat::AsType, AddOne__Lambda>;
    type Flip = TFn::Lambda<TBool::AsType, TBool::AsType, FlipBool__Lambda>;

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
        TVec::Map<
            TNat::AsType,
            TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
            TNat::AsType,
            Inc,
        >,
        TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)],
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

Every attached `zfn` exposes a zero-generic `Name__Lambda` handle (re-exported by `use ... is zfn` imports) that is passed directly to `TFn::Lambda<A, B, Name__Lambda>`.

### Example 3 — Dependent & Indexed Codomains

The returned type can depend on term arguments (`DepPi`: the codomain is the large-eliminated family `Fam<N>`) or carry fixed index equations (`AppendSig`: the result length is `TNat::Add<V1::N, V2::N>`):

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    extern TNat::Add is zfn;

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

Non-indexed `decl zfn` signatures carry their own argument and precondition bounds internally, so attaching an upstream `zfn` directly to a local signature (like `impl<T: Type> zfn AppendSig { T = T } <V1, V2> for TVec::Append<T, V1, V2>;`) typechecks without repeating bounds or writing helper macros. *(For the generated carrier traits behind this, see [Part V — Macro & Builtins Compiler](../05-internals/macro-compiler.md).)*

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Attaching a `zfn` with an Incompatible Return Type

Even without any call sites, attaching a `Mode`-returning function to `NatOp` fails immediately at the attachment site:

```rust,does_not_compile
zfn AlwaysFast<N: TNat::Value>: Mode::Value {
    Mode::Fast
}

impl zfn NatOp {} for AlwaysFast<N>;
```

- Under **plain `rustc`**: **`E0277`** (`the trait bound ... is not satisfied`: the attachment's return bound `Mode::Value` cannot unify with `NatOp`'s declared `TNat::Value` codomain).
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

impl zfn AppendSig { T = TNat::AsType } for OneTooLong<V1, V2>; // E0271: N != Succ<Add<N1, N2>>.
```
