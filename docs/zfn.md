# `zfn` and `decl zfn` — Type-Level Functions

This document covers the syntax, lowering, calling conventions, control flow
(`match`, `{ let ...; expr }`, struct literals), and worked recursive examples
for `decl zfn`, standalone `zfn`, signature-implementing `zfn as Sig`, and
associated `zfn`s written inside `impl Dom { ... }` with the `Self` receiver
(§9).

---

## 1. Abstract Syntax

```ebnf
decl_zfn  ::= doc_attr* "decl" "zfn" Ident ("<" param_list ">")? ":" bound where_clause? ";"

zfn       ::= doc_attr* "zfn" ("as" path)? Ident "<" param_list ">" ":" bound where_clause?
              "{" use_item* body "}"

param_list ::= param ("," param)* ","?
param      ::= lifetime (":" lifetime)?        (* `'a`, `'a: 'b`; emitted before type params *)
             | Ident (":" bound)?              (* the bound may be omitted: `<T>` *)
             | "Self" ("<" atb_args ">")?      (* the receiver of an associated `zfn`, see §9 *)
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
arm        ::= doc_attr* ctor_path ("<" pat_args ">")? "=>" (body | "!")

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

- **Lifetime-first telescopes**: Lifetime parameters (`'a`, `'a: 'b`) precede
  the type parameters and ride every emitted list (`Input<'a>`,
  `InputArgs<'a, ...>`, `ImplCompute<'a>`, `Domain<'a>`, `CanCall<'a, ...>`,
  `Call<'a, ...>`, `AsTerm<'a, ...>`, `Apply<'a, TArgs..., F, TermArgs...>`).
  A recursive call passes them explicitly (`BorrowedLen::Call<'a, Tail>`), and
  ambient lifetimes referenced inside a compute block or struct literal are
  captured as generic parameters of the minted module.
- **Type-first telescopes**: Place `: Type` parameters before term parameters
  (e.g., `<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>`). Both
  `Callee::Call<...>` and `Sig::Apply<TArgs..., F, TermArgs...>` rely on this
  order. Every other parameter — a DTT term (`N: Nat::AsTrait`), an ordinary
  Rust type with a trait bound (`K: core::fmt::Debug`), or an unbounded name
  (`T`) — is a term argument riding `Interface::InputArgs` / `Apply` after `F`.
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

## 2. What `zfn` and `decl zfn` Emit (`CanCall` 0-Generic Cascade ABI)

### 2.1 `decl zfn`

`decl zfn Sig<Args...>: Ret;` emits a full first-class domain
(`formation`, `intro::{Interface, Lambda}`, `elim`, `AsTrait`, `conv`) plus:
- Positional `pub trait Input` (`type _0`, `type _1`, ...), `InInput<AllArgs...>`,
  `pub trait Domain: Input { type Out: Ret; }`, and `InDomain<AllArgs...>`,
- `intro::Interface<TArgs...>` and `AsTrait<TArgs...>` carrying the GAT
  `type InputArgs<TermArgs...>: InInput<AllArgs...>;` (forwarded on
  `Lambda<TArgs..., I>` via `I::InputArgs<TermArgs...>`),
- `pub type Apply<TArgs..., F: AsTrait<TArgs...>, TermArgs...> where F::InputArgs<TermArgs...>: Domain<...>, <where_preds> = <F::InputArgs<TermArgs...> as Domain>::Out;`.

An explicit `where` clause is a precondition on the arguments: it rides `Input`,
`InInput`, `Domain`, `InDomain`, `Interface`, `AsTrait`, and `Apply`, so every
call site must discharge it, and a `zfn as Sig` implementing the signature must
carry it too (like any Rust impl).

### 2.2 Standalone `zfn`

`zfn Name<Args...>: Ret { ... }` emits `pub mod Name` containing:
- `pub trait Input` + `pub struct InputArgs<Args...>` (registered with
  `Dtt::Meta::Interface` + `Dtt::IsDtt<Dtt::MetaKind::Zfn>`) + `InInput<Args...>`
- `pub trait ImplCompute: Input { [type __PreK: ...;] type _Ret: Ret; }`
- `pub trait Domain: Input { [type __PreK: ...;] type Out: Ret; }` + `InDomain<Args...>`
- Hidden `Carrier<Args...>` (`impl Carrier for () { type In = InputArgs<Args...>; }`),
  `pub trait CanCall<Args...>: Carrier<..., In = InputArgs<...>> + Carrier<..., In: Domain<..., Out = <Self as CanCall<...>>::Out>> { type Out: Ret; }`,
  and `pub type Call<Args...> where (): CanCall<Args...> = <() as CanCall<Args...>>::Out;`
- One `impl ImplCompute for InputArgs<...>` (direct expression or delegating to `_match_0`)
- Any minted child modules (`_match_k`, `_block_k`, `_struct_k`).

### 2.3 Signature-implementing `zfn as Sig`

`zfn as Sig Name<Args...>: Ret { ... }` emits `pub mod Name` containing:
- `pub struct Witness;` + `impl<TArgs...> Sig::Interface<TArgs...> for Witness { type InputArgs<TermArgs...> = InputArgs<AllArgs...>; }`
- `pub type AsTerm<TArgs...> = Sig::Lambda<TArgs..., Witness>;`
- Local `pub struct InputArgs<AllArgs...>` (registered with
  `Dtt::Meta::Interface` + `Dtt::IsDtt<Dtt::MetaKind::Zfn>`) implementing
  `Sig::Input` and `Sig::Domain`
- Local pinned `pub trait ImplCompute: Sig::Input<...>` + `impl ImplCompute for InputArgs<...>`
- Local `Carrier`, `CanCall`, and `Call` over `Sig::Domain`
- Any minted child modules (`_match_k`, `_block_k`, `_struct_k`).

Because `Witness` and `InputArgs` are local to the defining crate,
**`zfn as Sig` is RFC 2451 orphan-safe in any downstream crate**, even when
`Sig` was declared in an upstream crate.

---

## 3. Calling Convention & Obligation Minting

Inside `du_t3::program!`, functions are invoked in two forms:

| Form | Surface spelling | Minted `where`-clause obligation |
|---|---|---|
| Direct call (`zfn` or `zfn as Sig`) | `Callee::Call<Args...>` | `(): Callee::CanCall<Args...>` |
| Higher-order call (`decl zfn`) | `Sig::Apply<TArgs..., F, TermArgs...>` | `<F as Sig::AsTrait<TArgs...>>::InputArgs<TermArgs...>: Sig::InDomain<TArgs..., TermArgs...>` |

Both forms support multi-segment qualified paths (e.g., `my_mod::Double::Call<N>`).
Direct calls need no syntactic `TypeArgs` guessing. For
`Sig::Apply<TArgs..., F, TermArgs...>`, `: Type` arguments preceding `F` are
detected syntactically (`Type`-bound scope ident or path ending in `AsType`).

Calls appearing in a `zfn`'s own return bound (such as `Add::Call<V1::N, V2::N>`
in `VecAppend`) are extracted into ordered precondition pins (`__Pre0`, `__Pre1`,
...) on `ImplCompute` and `Domain` and elaborated onto `CanCall`'s supertraits,
keeping body-internal calls hidden from `CanCall`.

### Bottom-up ordering

`collect_calls` recurses into nested angle brackets **before** emitting the
outer call's obligation. For `DoubleConcat`'s body
`Concat::Call<T, Concat::Call<T, L1, L2>, L3>`, the emitted `where`-clause is:

```rust
where
    (): Concat::CanCall<T, L1, L2>,
    (): Concat::CanCall<T, Concat::Call<T, L1, L2>, L3>,
```

---

## 4. `match` Inside `zfn`

Every `match <scrut_expr> [as Dom::AsTrait<Params..., Idx [: Bound] = Expr, ...>] { ... }`
(top-level parameter matches, expression scrutinees, and nested matches, in
both `zfn` and `zfn as Sig`) lowers uniformly into a child module `_match_k`:

- `_match_k` contains the stripped capture telescope `Input`, `ImplCompute`,
  `Domain`, `InDomain`, zero-generic `DomainAsType`, `Motive`, `Matcher`, and
  one unbounded `Arm{Ctor}` struct per constructor implementing
  `InferType<Type = DomainAsType>` and `Input`.
- Each normal arm emits `impl ImplCompute for Arm{Ctor}` and
  `impl Domain for Arm{Ctor}`. An impossible arm (`Ctor<...> => !`) omits
  `ImplCompute` and `Domain`, keeping `Matcher` exhaustive while ensuring any
  call reaching that arm fails with `E0277` (`Arm{Ctor}: Domain`).
- The enclosing `ImplCompute` mints any scrutinee call obligations first, then
  `<<scrut_expr> as Dom::HasElim<...>>::Elim<_match_k::Matcher<...>>: _match_k::InDomain<...>`,
  and sets `type _Ret = <<<scrut_expr> as Dom::HasElim<...>>::Elim<_match_k::Matcher<...>>> as _match_k::Domain>::Out;`.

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

**Emitted `ImplCompute` + `_block_0` (the tail `match` is the nested child module `_match_0` inside `_block_0`):**

```rust
impl<M: Mode::AsTrait> ImplCompute for InputArgs<M>
where
    _block_0::LocalCapture<M>: _block_0::ComputeBlock<M>,
{
    type _Ret = <_block_0::LocalCapture<M> as _block_0::ComputeBlock<M>>::__Return;
}

#[doc(hidden)]
pub mod _block_0 {
    use super::__fn::*;
    use super::__scope;
    use super::__fn;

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
        (): Flip::CanCall<M>,
        <Flip::Call<M> as Mode::HasElim>::Elim<_match_0::Matcher>: _match_0::InDomain<Flip::Call<M>>,
    {
        type Once = Flip::Call<M>;
        type __Return = <<Self::Once as Mode::HasElim>::Elim<_match_0::Matcher> as _match_0::Domain>::Out;
    }

    /* `pub mod _match_0 { ... }` nested directly inside `_block_0`. */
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

Emitted `ImplCompute` arms (inside `_match_0`) + carriers:
```rust
impl ImplCompute for ArmFast
where
    _struct_0::Carrier: Config::Interface,
{
    type _Ret = Config::Data<_struct_0::Carrier>;
}

impl ImplCompute for ArmSafe
where
    _struct_1::Carrier: Config::Interface,
{
    type _Ret = Config::Data<_struct_1::Carrier>;
}

#[doc(hidden)]
pub mod _struct_0 {
    use super::__fn::*;
    use super::__scope;
    use super::__fn;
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
term argument: it rides `Interface::InputArgs` and follows `F` in `Apply`
(`RingOp::Apply<RingId::AsTerm, K, R>`), so `decl zfn` stays unambiguous and
its `AsType` / `Interface` / `Lambda` are only ever parameterized by `Type`s.
Constructor fields with plain Rust bounds (`Head: core::fmt::Debug`) may be
matched like any other field.

### Explicit `where` clauses

`zfn`, `zfn as Sig`, and `decl zfn` accept an optional `where` clause between
the result type and the body (or the terminating `;`). Its predicates are
preconditions on the arguments: they ride `InputArgs`, `InInput`, `InDomain`,
`Carrier`, `CanCall`, `Call` (and `Apply`), and every `ImplCompute`/`Domain`
arm impl, so **every call site must discharge them**.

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

**Emitted Rust (summary):**
```rust
pub mod Double {
    use super::*;
    use super as __scope;
    use self as __fn;
    use Nat::intro::*;

    pub struct Witness;
    impl NatOp::Interface for Witness {
        type InputArgs<N: Nat::AsTrait> = InputArgs<N>;
    }
    pub type AsTerm = NatOp::Lambda<Witness>;

    pub struct InputArgs<N: Nat::AsTrait>(::core::marker::PhantomData<fn() -> N>);
    impl<N: Nat::AsTrait> Dtt::Meta::Interface for InputArgs<N> { type Kind = Dtt::MetaKind::Zfn; }
    impl<N: Nat::AsTrait> Dtt::IsDtt<Dtt::MetaKind::Zfn> for InputArgs<N> {}

    impl<N: Nat::AsTrait> NatOp::Input for InputArgs<N> { type _0 = N; }

    pub trait ImplCompute: NatOp::Input {
        type _Ret: Nat::AsTrait;
    }

    impl<N: Nat::AsTrait> ImplCompute for InputArgs<N>
    where
        <N as Nat::HasElim>::Elim<_match_0::Matcher>: _match_0::InDomain<N>,
    {
        type _Ret = <<N as Nat::HasElim>::Elim<_match_0::Matcher> as _match_0::Domain>::Out;
    }

    impl<N: Nat::AsTrait> NatOp::Domain for InputArgs<N>
    where
        Self: ImplCompute,
    {
        type Out = <Self as ImplCompute>::_Ret;
    }

    /* `Carrier`, `CanCall`, `Call`, plus `pub mod _match_0` with
       `ArmZero`, `ArmSucc<K, IH_K>` (`where (): Double::CanCall<K>`), `Motive`, and `Matcher`. */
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

**Key emitted `_match_0` arm impls:**
```rust
impl<T: Type, L2: List::AsTrait<T>> ImplCompute for ArmNil<T, L2> {
    type _Ret = L2;
}

impl<T: Type, L2: List::AsTrait<T>, Head: TypeCheck<T>, Tail: List::AsTrait<T>, IH_Tail: TypeCheck<DomainAsType>>
    ImplCompute for ArmCons<T, L2, Head, Tail, IH_Tail>
where
    (): Concat::CanCall<T, Tail, L2>,
{
    type _Ret = Cons<T, Head, Concat::Call<T, Tail, L2>>;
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

**Emitted `ImplCompute` + `_block_0`:**
```rust
impl<A: Nat::AsTrait, B: Nat::AsTrait> ImplCompute for InputArgs<A, B>
where
    _block_0::LocalCapture<A, B>: _block_0::ComputeBlock<A, B>,
{
    type _Ret = <_block_0::LocalCapture<A, B> as _block_0::ComputeBlock<A, B>>::__Return;
}

#[doc(hidden)]
pub mod _block_0 {
    use super::__fn::*;
    use super::__scope;
    use super::__fn;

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
        (): Add::CanCall<A, B>,
        (): Double::CanCall<Add::Call<A, B>>,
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

**Emitted `_match_0` `ArmCons` impl (notice the minted `Apply` obligation on `F`):**
```rust
impl<F: NatOp::AsTrait, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>, IH_Tail: TypeCheck<DomainAsType>>
    ImplCompute for ArmCons<F, Head, Tail, IH_Tail>
where
    <F as NatOp::AsTrait>::InputArgs<Head>: NatOp::InDomain<Head>,
    (): MapNat::CanCall<F, Tail>,
{
    type _Ret = Cons<Nat::AsType, NatOp::Apply<F, Head>, MapNat::Call<F, Tail>>;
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

The `Cons` arm inside `_match_0` lowers the inner `match L2` into a nested
child module `_match_1` capturing `(T, L2, Head, Tail)` and delegates through
`<L2 as List::HasElim<T>>::Elim<_match_1::Matcher<T, Head, Tail>>`.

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

`Double::Call<N>` lowers to `_match_0`, with `ImplCompute for InputArgs<N>`
minting `(): Double::CanCall<N>` first and delegating through
`<Double::Call<N> as Nat::HasElim>::Elim<_match_0::Matcher>`:

```rust
impl<N: Nat::AsTrait> ImplCompute for InputArgs<N>
where
    (): Double::CanCall<N>,
    <Double::Call<N> as Nat::HasElim>::Elim<_match_0::Matcher>: _match_0::InDomain<Double::Call<N>>,
{
    type _Ret = <<Double::Call<N> as Nat::HasElim>::Elim<_match_0::Matcher> as _match_0::Domain>::Out;
}
```

### 8.7 `VecAppend` and `VecHead` with `=> !` (ATB-indexed GADTs)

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

    zfn VecHead<T: Type, K: Nat::AsTrait, V: Vec::AsTrait<T, N = Nat::Succ<K>>>: TypeCheck<T> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => !,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Head,
        }
    }
}
```

---

## 9. Associated `zfn` Inside `impl Dom { ... }`

A `zfn` or `zfn as Sig` may be declared inside an `impl Dom { ... }` block
(`docs/zenum.md` §6, `docs/zstruct.md` §7), where `Dom` is a `zenum` or
`zstruct` declared in the same `program!` block. Its module is nested inside
`pub mod Dom` (`Nat::Add`, `Pair::Swap`), and it may name its receiver with
`Self`.

### 9.1 The `Self` receiver

Inside an associated `zfn`, `Self` is the receiver. In the parameter list it
is itself a parameter, and it is desugared before lowering:

| Written | Lowered parameter |
|---|---|
| `Self` | `__Self: Dom::AsTrait<target_args...>` |
| `Self<Refinements...>` | `__Self: Dom::AsTrait<target_args..., Refinements...>` |
| `Self: Bound` | `__Self: Bound` (the explicit bound *replaces* the receiver bound, so spell out the point judgement — `Self: Dom::AsTrait<...> + Bound` — whenever the body still uses the receiver as a domain term) |

`target_args...` are the arguments written on the `impl` target. Every other
`Self` — in the remaining parameter bounds, the result bound, the `where`
clause, the `use` items, and the body (`match Self`, `Self::N`, calls,
`let` blocks, struct literals) — is rewritten to `__Self`. Runtime `fn`
bodies inside struct literals are never entered, so Rust's own `Self` keeps
its meaning there.

```rust
du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    decl zfn NatOp<N: Nat::AsTrait>: Nat::AsTrait;

    impl Nat {
        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }

        /// Only callable on `Zero`: an explicit receiver bound replaces the
        /// default one, so it spells out the point judgement itself.
        zfn SuccZero<Self: Nat::AsTrait + AssertEq<Zero>>: Nat::AsTrait {
            Nat::Succ<Self>
        }

        /// An associated `zfn as Sig` keeps its first-class term.
        zfn as NatOp Twice<Self>: Nat::AsTrait {
            Nat::Add::Call<Self, Self>
        }
    }
}

fn assert_defeq<L: AssertEq<R>, R>() {}
type Two = Nat::Succ<Nat::Succ<Zero>>;
assert_defeq::<Nat::Add::Call<Two, Two>, Nat::Succ<Nat::Succ<Two>>>();
assert_defeq::<Nat::SuccZero::Call<Zero>, Nat::Succ<Zero>>();
assert_defeq::<NatOp::Apply<Nat::Twice::AsTerm, Two>, Nat::Succ<Nat::Succ<Two>>>();
```

### 9.2 `impl` Parameters

The parameters of `impl<T: Type, ...> Dom<...> { ... }` are prepended to the
telescope of every associated `zfn`, before its own parameters, so
`Self`'s bound can mention them and they are always in scope:

```rust
du_t3::program! {
    /// Length-indexed vectors (ATB-indexed GADT).
    zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
            => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
    }

    impl<T: Type> Vec<T> {
        /// The length index of the receiver.
        zfn VLength<Self>: Nat::AsTrait {
            Self::N
        }
    }
}

/// `Vec::VLength::Call<T, V>` takes the `impl` parameter `T` first, then the
/// receiver, and normalizes to the receiver's index `V::N`.
fn check_length<V: Vec::AsTrait<Nat::AsType>>() {
    assert_defeq::<Vec::VLength::Call<Nat::AsType, V>, V::N>();
}
```

Because they are already in scope, an associated `zfn` parameter that
declares the same name again is rejected with a spanned `compile_error!`.

### 9.3 Emission

The associated `zfn` lowers to the same module as a top-level one (§2), only
nested in `Dom` and with the receiver as a plain parameter. For `Nat::Add`:

```rust
pub mod Nat {
    /* ... the `zenum Nat` ABI ... */

    pub mod Add {
        use super::super::*;
        #[allow(unused_imports)]
        use super::super::Nat;
        #[allow(unused_imports)]
        use super::Add as Add;
        #[allow(unused_imports)]
        use super::super as __scope;
        #[allow(unused_imports)]
        use self as __fn;
        use Nat::intro::*;

        pub trait Input {
            type __Self: Nat::AsTrait;
            type M: Nat::AsTrait;
        }
        pub struct InputArgs<__Self: Nat::AsTrait, M: Nat::AsTrait>(
            ::core::marker::PhantomData<fn() -> (__Self, M)>,
        );
        /* `Dtt::IsDtt<Zfn>` on `InputArgs`, `ImplCompute`, `Domain`, `_match_0`,
           `Carrier`, `CanCall`, and `Call<__Self, M>`, identical to a top-level `zfn`. */
    }
}
```

- `use super::super::*;` reaches the user's scope directly, skipping `Dom`'s
  ABI names (`AsTrait`, `Motive`, `Matcher`, ...), so they never collide with
  child module items by glob.
- `use super::super::Nat;` binds the enclosing domain explicitly: `Nat::...`
  paths and `use Nat::intro::*;` resolve to it even when a prelude type has
  the same name (`Vec`, `Option`, ...).
- `use super::Add as Add;` binds the function's own name, so a recursive
  `Add::Call<K, M>` always denotes this function — never an outer item of the
  same name, such as a top-level `zfn Add`.
- Minted `_match_k`, `_block_k`, and `_struct_k` children import through
  `__scope` and `__fn` (`use super::__fn::*; use super::__scope; use super::__fn;`),
  so the chain reaches the user's scope at any nesting depth.

`du-t3-driver` discovers the associated function through the same
`Dtt::IsDtt<Zfn>` marker on `InputArgs` and verifies it identically
(`docs/driver.md` §2.2).

### 9.4 Naming Rules and Limits

- The attached function lives in `Dom`'s namespace: callers write
  `Dom::Name::Call<...>` (`Nat::Add::Call<Two, Three>`), and a sibling
  associated function is likewise named through the domain
  (`Nat::Add::Call<Self, Self>`), never by its bare name.
- An attached name must not collide with an item of the domain (`Nat::Succ`
  is the constructor, so an attached `zfn` cannot be called `Succ`).
- On an ATB-indexed domain a refined receiver (`Self<N = Nat::Succ<K>>`) works
  for projections, delegation, and direct `match Self` when impossible
  constructors use `=> !` (for example `TVec::Head` writing `VNil<T> => !`).
  Otherwise, to match an indexed receiver with all constructors live, bind the
  index to the receiver's own projection:
  `match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N>`. An
  inferred `match Self` without any binding is rejected by `du-t3-driver` in
  Phase 2A, like any other indexed match.

```rust
du_t3::program! {
    /// Length-indexed vectors (ATB-indexed GADT).
    zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
            => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
    }

    impl<T: Type> Vec<T> {
        /// Whether the receiver is empty (an indexed receiver is matched by
        /// binding its index to `Self::N`).
        zfn IsEmpty<Self>: Mode::AsTrait {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => Mode::Fast,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Mode::Safe,
            }
        }

        /// The head of a vector indexed `Succ<K>`, by delegating to the total
        /// `VecHead` (§8.7) with the refined receiver.
        zfn VHead<K: Nat::AsTrait, Self<N = Nat::Succ<K>>>: TypeCheck<T> {
            VecHead::Call<T, K, Self>
        }
    }
}
```
