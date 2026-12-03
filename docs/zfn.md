# `zfn` and `decl zfn` — Type-Level Functions

This document covers the syntax, lowering, calling conventions, control flow
(`match`, `{ let ...; expr }`, struct literals), and worked recursive examples
for `decl zfn`, standalone `zfn`, and signature-implementing `zfn as Sig`.

---

## 1. Abstract Syntax

```ebnf
decl_zfn  ::= doc_attr* "decl" "zfn" Ident ("<" param_list ">")? ":" bound ";"

zfn       ::= doc_attr* "zfn" ("as" path)? Ident "<" param_list ">" ":" bound
              "{" use_item* body "}"

param_list ::= param ("," param)* ","?
param      ::= Ident ":" bound
use_item   ::= "use" tokens ";"

body       ::= match_expr
             | let_block
             | struct_lit
             | expr_tokens

match_expr ::= "match" scrut_expr "as" Dom_path "::" "AsTrait" ("<" scrut_args ">")?
               "{" arm ("," arm)* ","? "}"
scrut_args ::= scrut_arg ("," scrut_arg)* ","?
scrut_arg  ::= type_tokens                     (* positional domain parameter *)
             | Ident (":" bound)? "=" type_tokens (* ATB index binding *)
arm        ::= doc_attr* ctor_path ("<" pat_args ">")? "=>" body

let_block  ::= "{" let_stmt* expr_tokens "}"
let_stmt   ::= "let" Ident ":" bound "=" expr_tokens ";"

struct_lit ::= Dom_path "::" "AsTrait" ("<" args ">")? "{" lit_item* "}"
lit_item   ::= doc_attr* (
                 "type"  Ident "=" expr_tokens ";"
               | "const" Ident ":" rust_ty "=" expr_tokens ";"
               | "fn"    Ident "(" fn_params? ")" ("->" rust_ty)? "{" tokens "}"
               )
```

### Key grammar notes

- **Type-first telescopes**: Place `: Type` parameters before term parameters
  (e.g., `<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>`). Both
  `Callee::Call<...>` and `Sig::Apply<TArgs..., F, TermArgs...>` rely on this
  order.
- **Expression scrutinees**: `scrut_expr` in `match <scrut_expr> as ...` is an
  arbitrary expression (`N`, `Double::Call<N>`, `Config::Tag<C>`,
  `<I as Pair::Interface<T1, T2>>::Fst`). Angle-bracket depth is tracked while
  scanning for `as`, so `<I as Trait>::Field as Dom::AsTrait` parses cleanly.
- **Nested matches** work inside both standalone `zfn` and `zfn as Sig`.
- **Compute blocks** (`{ let ...; expr }`) must end in an expression (a trailing
  `match` inside a `{ let ...; }` block is rejected with a spanned
  `compile_error!`).
- **Trailing tokens** after any `zfn` body are rejected with a spanned
  `compile_error!`.

---

## 2. What `zfn` and `decl zfn` Emit (`Body: Eval<AllArgs...>`)

### 2.1 `decl zfn`

`decl zfn Sig<Args...>: Ret;` emits a full first-class domain
(`formation`, `intro::{Interface, Lambda}`, `elim`, `AsTrait`, `conv`) plus:
- `pub trait Eval<AllArgs...> where <sig_obligs> { type Out: Ret; }`,
- Forwarding blanket `impl<TArgs..., I: Interface<TArgs...>, TermArgs...> Eval<AllArgs...> for Lambda<TArgs..., I> where I: Eval<AllArgs...>, <sig_obligs>`,
- `pub type Apply<TArgs..., F: AsTrait<TArgs...>, TermArgs...> where <sig_obligs> = <F as Eval<AllArgs...>>::Out;`.

### 2.2 Standalone `zfn`

`zfn Name<Args...>: Ret { ... }` emits `pub mod Name` containing:
- `pub struct Body;` (registered with `Dtt::Meta::Interface` + `Dtt::IsDtt<Dtt::MetaKind::Zfn>`)
- `pub trait Eval<AllArgs...> where <sig_obligs> { type Out: Ret; }`
- `pub type Call<AllArgs...> where <sig_obligs> = <Body as Eval<AllArgs...>>::Out;`
- Zero or one `_match_0_check` witness (when the body is a top-level direct
  parameter match)
- One `impl Eval<...> for Body` clause per arm (or one direct clause)
- Any minted child modules (`_match_k`, `_block_k`, `_struct_k`).

### 2.3 Signature-implementing `zfn as Sig`

`zfn as Sig Name<Args...>: Ret { ... }` emits `pub mod Name` containing:
- `pub struct Body;` (registered with `Dtt::Meta::Interface` + `Dtt::IsDtt<Dtt::MetaKind::Zfn>`) + `impl<TArgs...> Sig::Interface<TArgs...> for Body {}`
- `pub type AsTerm<TArgs...> = Sig::Lambda<TArgs..., Body>;`
- `pub use Sig::Eval;` (directly re-exporting `Sig::Eval` — no local bridge trait needed!)
- `pub type Call<AllArgs...> where <sig_obligs> = <Body as Sig::Eval<AllArgs...>>::Out;`
- `_match_0_check` witness (if top-level direct match)
- One `impl Sig::Eval<...> for Body` per arm (or one direct clause)
- Any minted child modules (`_match_k`, `_block_k`, `_struct_k`).

Because `Body` is local to the defining crate, **`zfn as Sig` is RFC 2451
orphan-safe in any downstream crate**, even when `Sig` was declared in an
upstream crate.

---

## 3. Calling Convention & Obligation Minting

Inside `du_t3::program!`, functions are invoked in two forms:

| Form | Surface spelling | Minted `where`-clause obligation |
|---|---|---|
| Direct call (`zfn` or `zfn as Sig`) | `Callee::Call<Args...>` | `Callee::Body: Callee::Eval<Args...>` |
| Higher-order call (`decl zfn`) | `Sig::Apply<TArgs..., F, TermArgs...>` | `F: Sig::Eval<TArgs..., TermArgs...>` |

Both forms support multi-segment qualified paths (e.g., `my_mod::Double::Call<N>`).
Because all arguments live directly on `Eval<AllArgs...>`, direct calls need no
syntactic `TypeArgs` guessing. For `Sig::Apply<TArgs..., F, TermArgs...>`, `: Type`
arguments preceding `F` are still detected syntactically (`Type`-bound scope
ident or path ending in `AsType`).

Signature calls appearing in a `zfn`'s own parameter bounds or return bound
(such as `Add::Call<V1::N, V2::N>` in `VecAppend` or `IfSuccOr::Call<T, V::N>`
in `VecHeadHelper`) are minted onto `trait Eval` and `pub type Call`, and
instantiated automatically at recursive self-call sites.

### Bottom-up ordering

`collect_calls` recurses into nested angle brackets **before** emitting the
outer call's obligation. For `DoubleConcat`'s body
`Concat::Call<T, Concat::Call<T, L1, L2>, L3>`, the emitted `where`-clause is:

```rust
where
    Concat::Body: Concat::Eval<T, L1, L2>,
    Concat::Body: Concat::Eval<T, Concat::Call<T, L1, L2>, L3>,
```

---

## 4. `match` Inside `zfn`

`match <scrut_expr> as Dom::AsTrait<Params..., Idx [: Bound] = Expr, ...> { ... }`
lowers in one of two ways:

1. **Direct parameter match (top-level `zfn` body, `<scrut_expr>` is a `zfn`
   parameter):**
   Each arm becomes an `impl Eval<..., Ctor<...>, ...> for Body` directly on
   `Name` (qualifying `Scrut::Idx` projections in remaining parameter bounds as
   `<Ctor<...> as Dom::HasElim<Params...>>::Idx`), plus `mod _match_0_check`.
2. **Expression scrutinee or nested match (including inside `zfn as Sig`):**
   Mints a standalone child module `_match_k` (`k >= 1`) with its own `Body`,
   `Eval`, `Call`, clauses, and `_match_k_check`:
   - If `<scrut_expr>` is an ambient identifier, `_match_k` captures the
     transitive closure of ambient variables mentioned by the match and
     dispatches on that variable's slot.
   - If `<scrut_expr>` is a compound expression (e.g., `Double::Call<N>` or
     `Config::Tag<C>`), `_match_k` captures the ambient variables needed by the
     arms/type/return and appends a fresh `__Scrut: Dom::AsTrait<...>` slot.
     The enclosing clause mints the scrutinee's call obligations first,
     followed by `_match_k::Body: _match_k::Eval<caps..., scrut_expr>`, and
     outputs `_match_k::Call<caps..., scrut_expr>`.

---

## 5. `let` Compute Blocks Inside `zfn`

A braced block `{ let X: Bound1 = Rhs1; let Y: Bound2 = Rhs2; FinalExpr }`
lowers into a hidden child module `_block_k`:

- `trait Capture<TArgs...>` — captured non-`Type` ambient variables as
  associated types (captured `Type` params ride as generic trait params).
- `trait ComputeBlock<TArgs...>: Capture<TArgs...>` — each `let` binding as an
  associated type `type X: Bound1;`, followed by `type __Return: Ret;`.
- `struct LocalCapture<Caps...>` — implements `Capture` and `ComputeBlock`.

**Why `where`-clauses substitute earlier `let` RHSs:**
Referencing `Self::X` inside `impl ComputeBlock`'s own `where`-clause triggers
trait-solver recursion overflow (`E0275`). The emitter therefore transitively
substitutes earlier `let` names with their right-hand sides inside the
`where`-clause while keeping `Self::X` in the associated-type definitions.

The enclosing clause carries only `_block_k::LocalCapture<Caps...>: _block_k::ComputeBlock<TArgs...>`
and evaluates to `<_block_k::LocalCapture<Caps...> as _block_k::ComputeBlock<TArgs...>>::__Return`.

---

## 6. Returning a `zstruct` Instance (`ToSchema` / `MakeConfig`)

Returning a `Dom::AsTrait<TArgs...> { ... }` literal from a `zfn` or match arm
mints a hidden `_struct_k` carrier module (see `docs/zstruct.md` §4 for the full
`ToSchema` example):

```rust
du_t3::program! {
    zfn MakeConfig<M: Mode::AsTrait>: Config::AsTrait {
        use Mode::*;
        match M as Mode::AsTrait {
            Fast => Config::AsTrait {
                type Tag = Fast;
                const MAX_RETRIES: usize = 0;
                fn label() -> &'static str { "fast" }
            },
            Safe => Config::AsTrait {
                type Tag = Safe;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "safe" }
            },
        }
    }
}
```

Emitted clauses + carriers:
```rust
impl Eval<Fast> for Body
where
    _struct_0::Carrier: Config::Interface,
{
    type Out = Config::Data<_struct_0::Carrier>;
}

impl Eval<Safe> for Body
where
    _struct_1::Carrier: Config::Interface,
{
    type Out = Config::Data<_struct_1::Carrier>;
}

#[doc(hidden)]
pub mod _struct_0 {
    use super::*;
    pub struct Carrier;
    impl Config::Interface for Carrier {
        type Tag = Fast;
        const MAX_RETRIES: usize = 0;
        fn label() -> &'static str { "fast" }
    }
}
// ... and `_struct_1` for `Safe`.
```

---

## 7. Worked Examples of Recursive Functions & Their Emissions

### 7.1 `Double` (`zfn as NatOp`)

```rust
du_t3::program! {
    decl zfn NatOp<N: Nat::AsTrait>: Nat::AsTrait;

    zfn as NatOp Double<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Succ<Succ<Double::Call<K>>>,
        }
    }
}
```

**Emitted Rust:**
```rust
pub mod Double {
    use super::*;
    use Nat::intro::*;

    pub struct Body;
    impl Dtt::Meta::Interface for Body { type Kind = Dtt::MetaKind::Zfn; }
    impl Dtt::IsDtt<Dtt::MetaKind::Zfn> for Body {}

    impl NatOp::Interface for Body {}
    pub type AsTerm = NatOp::Lambda<Body>;
    pub use NatOp::Eval;

    pub type Call<N: Nat::AsTrait> = <Body as NatOp::Eval<N>>::Out;

    #[allow(dead_code)]
    mod _match_0_check {
        use super::*;
        struct Motive;
        impl Nat::Motive for Motive { type At<P: Nat::HasElim> = Unit::AsType; }
        struct Matcher;
        impl Nat::Matcher for Matcher {
            type Motive = Motive;
            type Zero = Unit::Tt;
            type Succ<K: Nat::AsTrait, IH_K: TypeCheck<Unit::AsType>> = Unit::Tt;
        }
    }

    impl NatOp::Eval<Zero> for Body {
        type Out = Zero;
    }

    impl<K: Nat::AsTrait> NatOp::Eval<Succ<K>> for Body
    where
        Double::Body: Double::Eval<K>,
    {
        type Out = Succ<Succ<Double::Call<K>>>;
    }
}
```

### 7.2 `Concat` (polymorphic `zfn as ListBinOp`)

```rust
du_t3::program! {
    zfn as ListBinOp Concat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                Cons<T, Head, Concat::Call<T, Tail, L2>>,
        }
    }
}
```

**Key emitted clauses:**
```rust
impl<T: Type, L2: List::AsTrait<T>> ListBinOp::Eval<T, Nil<T>, L2> for Body {
    type Out = L2;
}

impl<Head: TypeCheck<T>, Tail: List::AsTrait<T>, T: Type, L2: List::AsTrait<T>>
    ListBinOp::Eval<T, Cons<T, Head, Tail>, L2> for Body
where
    Concat::Body: Concat::Eval<T, Tail, L2>,
{
    type Out = Cons<T, Head, Concat::Call<T, Tail, L2>>;
}
```

### 7.3 `AddThenDouble` (compute block `{ let ...; expr }`)

```rust
du_t3::program! {
    zfn AddThenDouble<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        {
            let Sum: Nat::AsTrait = Add::Call<A, B>;
            Double::Call<Sum>
        }
    }
}
```

**Emitted clause + `_block_0`:**
```rust
impl<A: Nat::AsTrait, B: Nat::AsTrait> Eval<A, B> for Body
where
    _block_0::LocalCapture<A, B>: _block_0::ComputeBlock,
{
    type Out = <_block_0::LocalCapture<A, B> as _block_0::ComputeBlock>::__Return;
}

#[doc(hidden)]
pub mod _block_0 {
    use super::*;

    pub trait Capture {
        type A: Nat::AsTrait;
        type B: Nat::AsTrait;
    }

    pub trait ComputeBlock: Capture {
        type Sum: Nat::AsTrait;
        type __Return: Nat::AsTrait;
    }

    pub struct LocalCapture<A: Nat::AsTrait, B: Nat::AsTrait>(
        ::core::marker::PhantomData<fn() -> (A, B)>,
    );

    impl<A: Nat::AsTrait, B: Nat::AsTrait> Capture for LocalCapture<A, B> {
        type A = A;
        type B = B;
    }

    impl<A: Nat::AsTrait, B: Nat::AsTrait> ComputeBlock for LocalCapture<A, B>
    where
        Add::Body: Add::Eval<A, B>,
        Double::Body: Double::Eval<Add::Call<A, B>>,
    {
        type Sum = Add::Call<A, B>;
        type __Return = Double::Call<Self::Sum>;
    }
}
```

### 7.4 `MapNat` (higher-order recursive function)

```rust
du_t3::program! {
    zfn MapNat<F: NatOp::AsTrait, L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, NatOp::Apply<F, Head>, MapNat::Call<F, Tail>>,
        }
    }
}
```

**Emitted `Cons` clause (notice the minted `Apply` obligation on `F`):**
```rust
impl<Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>, F: NatOp::AsTrait>
    Eval<F, Cons<Nat::AsType, Head, Tail>> for Body
where
    F: NatOp::Eval<Head>,
    MapNat::Body: MapNat::Eval<F, Tail>,
{
    type Out = Cons<Nat::AsType, NatOp::Apply<F, Head>, MapNat::Call<F, Tail>>;
}
```

### 7.5 `SmartConcat` (nested `match` inside `zfn as ListBinOp`)

```rust
du_t3::program! {
    zfn as ListBinOp SmartConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> => match L2 as List::AsTrait<T> {
                Nil<T> => Cons<T, Head, Tail>,
                Cons<T, H2: TypeCheck<T>, T2: List::AsTrait<T>> =>
                    Cons<T, Head, Concat::Call<T, Tail, Cons<T, H2, T2>>>,
            },
        }
    }
}
```

The `Cons` arm lowers the inner `match L2` into a standalone child module
`_match_1` capturing `(T, L2, Head, Tail)` with `scrut_slot = 1` (`L2`) and
mints `_match_1::Body: _match_1::Eval<T, L2, Head, Tail>` on `Body`'s `Cons`
clause.

### 7.6 `IsDoubleZero` (expression scrutinee)

```rust
du_t3::program! {
    zfn IsDoubleZero<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        match Double::Call<N> as Nat::AsTrait {
            Zero => Mode::Fast,
            Succ<K: Nat::AsTrait> => Mode::Safe,
        }
    }
}
```

Because `Double::Call<N>` is not a bare parameter of `IsDoubleZero`, it lowers
to a single forwarding clause delegating to child module `_match_1` (whose sole
parameter is `__Scrut: Nat::AsTrait`):

```rust
impl<N: Nat::AsTrait> Eval<N> for Body
where
    Double::Body: Double::Eval<N>,
    _match_1::Body: _match_1::Eval<Double::Call<N>>,
{
    type Out = _match_1::Call<Double::Call<N>>;
}
```

### 7.7 `VecAppend` and constructive `VecHead` (ATB-indexed GADTs + large elimination)

```rust
du_t3::program! {
    zfn VecAppend<T: Type, V1: Vec::AsTrait<T>, V2: Vec::AsTrait<T>>:
        Vec::AsTrait<T, N = Add::Call<V1::N, V2::N>>
    {
        use super::Vec::intro::*;
        match V1 as Vec::AsTrait<T, N: Nat::AsTrait = V1::N> {
            VNil<T> => V2,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                VCons<T, Head, VecAppend::Call<T, Tail, V2>>,
        }
    }

    zfn IfSuccOr<P: Type, M: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => P,
            Succ<K: Nat::AsTrait> => Unit::AsType,
        }
    }

    zfn VecHeadHelper<
        T: Type,
        V: Vec::AsTrait<T>,
        H: TypeCheck<IfSuccOr::Call<T, V::N>>,
    >: TypeCheck<T> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => H,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Head,
        }
    }

    zfn VecHead<T: Type, K: Nat::AsTrait, V: Vec::AsTrait<T, N = Nat::Succ<K>>>: TypeCheck<T> {
        VecHeadHelper::Call<T, V, Unit::Tt>
    }
}
```
