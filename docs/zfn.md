# `zfn` and `decl zfn` — Type-Level Functions

This document covers the syntax, lowering, calling conventions, control flow
(`match`, `{ let ...; expr }`, struct literals), and worked recursive examples
for `decl zfn`, standalone `zfn`, and signature-implementing `zfn as Sig`.

---

## 1. Abstract Syntax

```ebnf
decl_zfn  ::= doc_attr* "decl" "zfn" Ident ("<" param_list ">")? ":" bound where_clause? ";"

zfn       ::= doc_attr* "zfn" ("as" path)? Ident "<" param_list ">" ":" bound where_clause?
              "{" use_item* body "}"

param_list ::= param ("," param)* ","?
param      ::= Ident (":" bound)?              (* the bound may be omitted: `<T>` *)
where_clause ::= "where" predicate ("," predicate)*
predicate ::= type_tokens ":" bounds           (* `Subject: Bound`, e.g. `T: Clone + Send` *)
            | "AssertEq" "<" type_tokens "," type_tokens ">"   (* sugar for `L: AssertEq<R>` *)
use_item   ::= "use" tokens ";"

body       ::= match_expr
             | let_block
             | struct_lit
             | expr_tokens

match_expr ::= "match" scrut_expr ("as" Dom_path "::" "AsTrait" ("<" scrut_args ">")?)?
               "{" arm ("," arm)* ","? "}"     (* `as ...` is optional, see below *)
scrut_args ::= scrut_arg ("," scrut_arg)* ","?
scrut_arg  ::= type_tokens                     (* positional domain parameter *)
             | Ident (":" bound)? "=" type_tokens (* ATB index binding *)
arm        ::= doc_attr* ctor_path ("<" pat_args ">")? "=>" body

let_block  ::= "{" let_stmt* body "}"          (* the tail is itself a body form *)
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
  order. Every other parameter — a DTT term (`N: Nat::AsTrait`), an ordinary
  Rust type with a trait bound (`K: core::fmt::Debug`), or an unbounded name
  (`T`) — is a term argument riding the `Eval` telescope after `F` in `Apply`.
- **Optional parameter bounds**: `<T>` is an unbounded generic parameter and
  `<T: SomeRustTrait>` an ordinary Rust trait bound; neither needs an
  artificial `Type` wrapper (see §7).
- **Expression scrutinees**: `scrut_expr` in `match <scrut_expr> as ...` is an
  arbitrary expression (`N`, `Double::Call<N>`, `Config::Tag<C>`,
  `<I as Pair::Interface<T1, T2>>::Fst`). Angle-bracket depth is tracked while
  scanning for `as`, so `<I as Trait>::Field as Dom::AsTrait` parses cleanly.
- **Nested matches** work inside both standalone `zfn` and `zfn as Sig`.
- **Compute blocks** (`{ let ...; body }`) end in any body form: an
  expression, a `match`, a struct literal, or a nested block (see §5). Every
  `let` binding must declare its bound: `let X: = Y;` is rejected at parse
  time (*expected bound after `:` in `let` binding*), since the bound is what
  the block checks the right-hand side against.
- **Explicit `where` clauses** on `zfn`, `zfn as Sig`, and `decl zfn` are
  call-site preconditions (see §7).
- **Optional scrutinee types**: `match <scrut>` without `as ...` infers the
  scrutinee point judgement from the ambient bound of `<scrut>` when `<scrut>`
  is a bare in-scope variable (a `zfn` parameter, a match-arm pattern
  binding, or a `let` binding). A compound expression must still name its type
  with `as Dom::AsTrait<...>` (see §4).
- **Trailing tokens** after any `zfn` body are rejected with a spanned
  `compile_error!`.

---

## 2. What `zfn` and `decl zfn` Emit (`Body: Eval<AllArgs...>`)

### 2.1 `decl zfn`

`decl zfn Sig<Args...>: Ret;` emits a full first-class domain
(`formation`, `intro::{Interface, Lambda}`, `elim`, `AsTrait`, `conv`) plus:
- `pub trait Eval<AllArgs...> where <sig_obligs>, <where_preds> { type Out: Ret; }`,
- Forwarding blanket `impl<TArgs..., I: Interface<TArgs...>, TermArgs...> Eval<AllArgs...> for Lambda<TArgs..., I> where I: Eval<AllArgs...>, <sig_obligs>, <where_preds>`,
- `pub type Apply<TArgs..., F: AsTrait<TArgs...>, TermArgs...> where <sig_obligs>, <where_preds> = <F as Eval<AllArgs...>>::Out;`.

An explicit `where` clause is a precondition on the arguments: it rides `Eval`
and `Apply`, so every call site must discharge it, and a `zfn as Sig`
implementing the signature must carry it too (like any Rust impl).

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

`match <scrut_expr> [as Dom::AsTrait<Params..., Idx [: Bound] = Expr, ...>] { ... }`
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

### Inferred scrutinee types

The `as Dom::AsTrait<...>` annotation may be omitted when the scrutinee is a
bare identifier whose bound is already in scope — a `zfn` parameter, a
match-arm pattern binding, or a `let` binding:

```rust
du_t3::program! {
    zfn Triple<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Succ<Succ<Succ<Triple::Call<K>>>>,
        }
    }
}
```

`match N` inherits `N`'s bound (`Nat::AsTrait`) verbatim, exactly as if
`match N as Nat::AsTrait` had been written — including for polymorphic
domains (`match L` on `L: List::AsTrait<T>`) and ATB-indexed domains
(`match V` on `V: Vec::AsTrait<T, N = Nat::Succ<K>>` inherits the index
binding). Two rules keep this unambiguous:

- The inherited bound must be a `Domain::AsTrait<...>` point judgement. A
  variable bound by `TypeCheck<T>` cannot be matched without `as ...`
  (spanned `compile_error!`: *cannot infer the scrutinee type of `H`*), and an
  unbounded variable (declared `<X>`) is reported by name — *cannot infer match
  scrutinee type for unbounded variable `X`* — never as an empty bound.
- A compound expression (`Double::Call<N>`), or a name that is not an
  in-scope variable, must name its type:
  `match Double::Call<N> as Nat::AsTrait { ... }` (spanned `compile_error!`:
  *`match` on an expression requires an explicit scrutinee type* /
  *cannot infer the scrutinee type of `Q` (it is not an in-scope variable)*).

For an indexed `zenum` whose variable carries no index binding in scope
(`V: Vec::AsTrait<T>`), `du-t3-driver` still requires the explicit
`as Vec::AsTrait<T, N = ...>` form in Phase 2A.

---

## 5. `let` Compute Blocks Inside `zfn`

A braced block `{ let X: Bound1 = Rhs1; let Y: Bound2 = Rhs2; Tail }` lowers
into a hidden child module `_block_k`:

- `trait Capture<Caps...>` — the block's context: every captured ambient
  variable rides as a generic parameter carrying its own surface bound (bare
  for an unbounded `<T>`, an ordinary Rust bound for `<K: core::fmt::Debug>`).
- `trait ComputeBlock<Caps...>: Capture<Caps...>` — each `let` binding as an
  associated type `type X: Bound1;`, followed by `type __Return: Ret;`.
- `struct LocalCapture<Caps...>` — implements `Capture` and `ComputeBlock`.

Because the captures are generic parameters, they are always named directly
inside the block's bounds — never as opaque `Self::Name` projections — so a
capture may be unbounded, Rust-trait-bounded, or mentioned inside another
capture's bound (`R: Ring::AsTrait<K>` for a captured `K: core::fmt::Debug`).
Only the `let` bindings are associated types of `ComputeBlock`.

The tail `Tail` may be **any body form**: an expression, a `match`, a struct
literal, or a nested `{ let ...; ... }` block. The tail is lowered with the
captures and the `let` bindings as its scope, so it can match on a `let`-bound
variable (with inference) or read one from a struct literal. Any `_match_k`,
`_struct_k`, or nested `_block_k` modules it needs are minted as siblings of
the `_block_k` module, directly under the `zfn`.

**Why `where`-clauses substitute earlier `let` RHSs:**
Referencing `Self::X` inside `impl ComputeBlock`'s own `where`-clause triggers
trait-solver recursion overflow (`E0275`). The emitter therefore transitively
substitutes earlier `let` names with their right-hand sides inside the
`where`-clause while keeping `Self::X` in the associated-type definitions. The
same rule applies to a `match` or struct-literal tail: its obligations name the
scrutinee (or the carrier's captures) by the `let` right-hand side, while the
result `type __Return` spells them `Self::X`:

```rust
du_t3::program! {
    zfn FlipTwice<M: Mode::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        {
            let Once: Mode::AsTrait = Flip::Call<M>;
            match Once {
                Fast => Safe,
                Safe => Fast,
            }
        }
    }
}
```

**Emitted clause + `_block_0` (the tail `match` is the child module `_match_1`):**

```rust
impl<M: Mode::AsTrait> Eval<M> for Body
where
    _block_0::LocalCapture<M>: _block_0::ComputeBlock<M>,
{
    type Out = <_block_0::LocalCapture<M> as _block_0::ComputeBlock<M>>::__Return;
}

#[doc(hidden)]
pub mod _block_0 {
    use super::*;

    pub trait Capture<M: Mode::AsTrait> {}

    pub trait ComputeBlock<M: Mode::AsTrait>: Capture<M> {
        type Once: Mode::AsTrait;
        type __Return: Mode::AsTrait;
    }

    pub struct LocalCapture<M: Mode::AsTrait>(
        ::core::marker::PhantomData<fn() -> M>,
    );

    impl<M: Mode::AsTrait> Capture<M> for LocalCapture<M> {}

    impl<M: Mode::AsTrait> ComputeBlock<M> for LocalCapture<M>
    where
        Flip::Body: Flip::Eval<M>,
        _match_1::Body: _match_1::Eval<Flip::Call<M>>,
    {
        type Once = Flip::Call<M>;
        type __Return = _match_1::Call<Self::Once>;
    }
}
```

The `let` bounds stay on `ComputeBlock` (`type Once: Mode::AsTrait`), so an
ill-typed `let` is reported on its `type Once = ...` — with no `E0275` — and
`du-t3-driver`'s Phase 2B checks still apply to blocks with `match` tails.

The enclosing clause carries only `_block_k::LocalCapture<Caps...>: _block_k::ComputeBlock<Caps...>`
and evaluates to `<_block_k::LocalCapture<Caps...> as _block_k::ComputeBlock<Caps...>>::__Return`.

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

### Inline struct literals in expression positions

A `Dom::AsTrait [<TArgs>]? { ... }` literal may also be written wherever a
term expression is expected — inside a constructor argument, a call
argument, a `let` right-hand side, a field of another literal, or a `match`
scrutinee:

```rust
du_t3::program! {
    zenum Boxed<T: Type> {
        Empty<T>,
        Full<T, C: TypeCheck<T>>,
    }

    zfn MakeFull<U: Unit::AsTrait>: Boxed::AsTrait<Config::AsType> {
        Boxed::Full<Config::AsType, Config::AsTrait {
            type Tag = Mode::Safe;
            const MAX_RETRIES: usize = 2;
            fn label() -> &'static str { "inline" }
        }>
    }

    zfn Retag<U: Unit::AsTrait>: Mode::AsTrait {
        InvertConfigMode::Call<Config::AsTrait {
            type Tag = Mode::Fast;
            const MAX_RETRIES: usize = 0;
            fn label() -> &'static str { "arg" }
        }>
    }
}
```

A pre-pass over every expression token stream finds each
`Path::AsTrait [<...>]? { ... }` subexpression, mints a `_struct_k` carrier
module exactly as for a whole-body literal (capturing the ambient variables the
literal mentions), records its `Carrier<Caps...>: Dom::Interface<TArgs...>`
obligation on the enclosing clause, and replaces the literal with
`Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`. Brace groups that are not
struct literals — notably the `fn` bodies of an already-parsed literal — are
never entered.

---

## 7. Ordinary Rust Parameters and `where` Clauses

### Optional parameter bounds

A parameter's `: Bound` may be omitted, and may be any ordinary Rust trait
bound rather than a DTT judgement:

```rust
du_t3::program! {
    /// `T` is unbounded; `K` carries a plain Rust trait bound.
    zenum Ring<K: core::fmt::Debug> {
        RingNil<K>,
        RingCons<K, Head: core::fmt::Debug, Tail: Ring::AsTrait<K>>,
    }

    decl zfn RingOp<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K>;

    zfn as RingOp RingId<K: core::fmt::Debug, R: Ring::AsTrait<K>>: Ring::AsTrait<K> {
        use Ring::intro::*;
        match R {
            RingNil<K> => RingNil<K>,
            RingCons<K, Head: core::fmt::Debug, Tail: Ring::AsTrait<K>> => RingCons<K, Head, Tail>,
        }
    }
}
```

Only `: Type` parameters are *type arguments*: they parameterize `AsType`,
`Interface`, and `Lambda`, and precede the function term `F` in
`Sig::Apply`. Every other parameter — a DTT term (`R: Ring::AsTrait<K>`), a
Rust-trait-bounded type (`K: core::fmt::Debug`), or an unbounded name — is a
term argument: it rides the `Eval` telescope and follows `F` in `Apply`
(`RingOp::Apply<RingId::AsTerm, K, R>`), so `decl zfn` stays unambiguous and
its `AsType` / `Interface` / `Lambda` are only ever parameterized by `Type`s.
Constructor fields with plain Rust bounds (`Head: core::fmt::Debug`) may be
matched like any other field.

### Explicit `where` clauses

`zfn`, `zfn as Sig`, and `decl zfn` accept an optional `where` clause between
the result type and the body (or the terminating `;`). Its predicates are
preconditions on the arguments: they ride `Eval` and `Call` (and `Apply`), so
**every call site must discharge them**, and every clause of a `match` carries
them with the scrutinee replaced by the arm's constructor. Recursive
self-calls re-establish them for the recursive arguments.

```rust
du_t3::program! {
    /// `where` with a definitional-equality precondition.
    zfn AddZeroId<N: Nat::AsTrait>: Nat::AsTrait
    where
        AssertEq<Add::Call<N, Nat::Zero>, N>,
    {
        N
    }

    /// `where` with a Rust trait bound, riding every clause of a `match`.
    zfn SumTo<N: Nat::AsTrait>: Nat::AsTrait
    where
        u8: Clone,
    {
        use Nat::intro::*;
        match N {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Add::Call<Succ<K>, SumTo::Call<K>>,
        }
    }
}
```

Rust `where` clauses need a subject (`Subject: Bound`). Because the kernel's
`AssertEq<L, R>` judgement has its subject as the first type argument, the bare
form `where AssertEq<L, R>` is accepted as sugar for `where L: AssertEq<R>`
(a trailing comma is tolerated: `where AssertEq<L, R,>`); any other bare
predicate is rejected with a spanned `compile_error!` asking for
`Subject: Bound`. A false precondition is reported at the call site with
`E0277`:

```rust,compile_fail
fn call() {
    fn force<T>() {}
    force::<AddOneId::Call<Nat::Succ<Nat::Zero>>>(); // `Add<N, One> == N` is false
}
```

A `zfn as Sig` implementing a signature with a `where` clause must carry the
signature's predicates too, exactly like a Rust impl of a trait with `where`
clauses.

---

## 8. Worked Examples of Recursive Functions & Their Emissions

### 8.1 `Double` (`zfn as NatOp`)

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

### 8.2 `Concat` (polymorphic `zfn as ListBinOp`)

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

### 8.3 `AddThenDouble` (compute block `{ let ...; expr }`)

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
    _block_0::LocalCapture<A, B>: _block_0::ComputeBlock<A, B>,
{
    type Out = <_block_0::LocalCapture<A, B> as _block_0::ComputeBlock<A, B>>::__Return;
}

#[doc(hidden)]
pub mod _block_0 {
    use super::*;

    pub trait Capture<A: Nat::AsTrait, B: Nat::AsTrait> {}

    pub trait ComputeBlock<A: Nat::AsTrait, B: Nat::AsTrait>: Capture<A, B> {
        type Sum: Nat::AsTrait;
        type __Return: Nat::AsTrait;
    }

    pub struct LocalCapture<A: Nat::AsTrait, B: Nat::AsTrait>(
        ::core::marker::PhantomData<fn() -> (A, B)>,
    );

    impl<A: Nat::AsTrait, B: Nat::AsTrait> Capture<A, B> for LocalCapture<A, B> {}

    impl<A: Nat::AsTrait, B: Nat::AsTrait> ComputeBlock<A, B> for LocalCapture<A, B>
    where
        Add::Body: Add::Eval<A, B>,
        Double::Body: Double::Eval<Add::Call<A, B>>,
    {
        type Sum = Add::Call<A, B>;
        type __Return = Double::Call<Self::Sum>;
    }
}
```

### 8.4 `MapNat` (higher-order recursive function)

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

### 8.5 `SmartConcat` (nested `match` inside `zfn as ListBinOp`)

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

### 8.6 `IsDoubleZero` (expression scrutinee)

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

### 8.7 `VecAppend` and constructive `VecHead` (ATB-indexed GADTs + large elimination)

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
