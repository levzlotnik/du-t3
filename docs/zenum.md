# `zenum` — Inductive Domains

A `zenum` defines a closed, sealed algebraic data type (inductive domain) whose
constructors inhabit the type level and support exhaustive pattern matching.

---

## 1. Abstract Syntax

```ebnf
zenum      ::= doc_attr* "zenum" Ident generics? (":" type_params "->" "Type")? "{" ctor_list? "}"
generics   ::= "<" generic ("," generic)* ","? ">"
generic    ::= lifetime (":" lifetime)? | Ident (":" bound)?
lifetime   ::= "'" Ident
type_params ::= "<" param ("," param)* ","? ">"
param      ::= Ident (":" bound)?        (* the bound may be omitted: `<T>` *)
ctor_list  ::= ctor ("," ctor)* ","?
ctor       ::= doc_attr* Ident ("<" arg ("," arg)* ","? ">")? ("=>" ret_type)?
arg        ::= Ident ":" bound          (* typed field or parameter coordinate *)
             | type_tokens              (* bare domain param coordinate, e.g. `T` *)
ret_type   ::= Dom "::" "AsTrait" ("<" ret_arg ("," ret_arg)* ">")?
ret_arg    ::= type_tokens              (* positional parameter coordinate *)
             | Ident "=" type_tokens    (* ATB index assignment, e.g. `N = Nat::Zero` *)
```

### Rules & shorthands

- **Uniform parameters vs. ATB indices**:
  - Uniform parameters `<Params...>` (left of `:`) may carry **any** bound
    (`T: Type`, `M: Mode::AsTrait`, `K: core::fmt::Debug`, etc.) or none at
    all (`<T>`); they remain fixed across all constructors and live on
    `AsType`, `AsTrait`, `HasElim`, `Motive`, and `Matcher`. Only `: Type`
    parameters are DTT *type* arguments; an unbounded or Rust-trait-bounded
    parameter is an ordinary generic parameter of the domain.
  - **Lifetime parameters** (`'a`, `'a: 'b`) may precede the type parameters
    (`zenum BorrowedList<'a> { ... }`). They are emitted first on every item
    (`AsType<'a, ...>`, `AsTrait<'a, ...>`, `HasElim<'a, ...>`, `Motive<'a,
    ...>`, `Matcher<'a, ...>`, `Input<'a>`, `CanCall<'a, ...>`, `Call<'a, ...>`) and on the
    constructor structs. A constructor may write the lifetime argument
    explicitly (`BNil<'a>`, `BCons<'a, Head: ..., Tail: BorrowedList::AsTrait<'a>>`),
    and a `match` binds it as usual (`match L as BorrowedList::AsTrait<'a> {
    BNil<'a> => ..., BCons<'a, ...> => ... }`).
  - Varying indices `: <Indices...> -> Type` (right of `:`) vary per
    constructor via `=> Dom::AsTrait<Params..., Idx = Expr, ...>`. They live as
    generic parameters on `AsType<Params..., Indices...>`, as associated types
    on `HasElim<Params...>` and `Motive<Params...>`, and as GAT parameters on
    `Matcher<Params...>::Motive<Indices...>`. An index bound may be omitted
    (`zenum TagBox<T: Type>: <Tag> -> Type` declares an **unbounded** index,
    inhabited by any type-level value): its associated types then carry no
    bound (`type Tag;`), and a `match` binds it without a bound too
    (`Tag = B::Tag`), exactly as it was declared (see §5).
- **Fresh index-binder sugar**:
  Inside a constructor field bound like
  `Tail: Vec::AsTrait<T, N = NPrev>`, if `NPrev` is a fresh single identifier
  not already declared on the constructor or domain, `du_t3::program!` strips `N = NPrev`
  from `Tail`'s bound (`Tail: super::AsTrait<T>`) and substitutes
  `NPrev ↦ Tail::N` in subsequent field bounds and the constructor's `=>`
  clause (so `VCons` needs no redundant `K: Nat::AsTrait` parameter!). Concrete
  index constraints such as `L: Expr::AsTrait<T = Nat::AsType>` stay verbatim.
- **Bare vs. typed coordinates**:
  - Writing `Nil<T>` inside `zenum List<T: Type>` reuses `T`'s bound (`Type`)
    from the domain header automatically — also for unbounded and
    Rust-trait-bounded parameters (`RingNil<K>` inside `zenum Ring<K: core::fmt::Debug>`).
  - Writing `Cons<S: Type, Head: TypeCheck<S>, Tail: List::AsTrait<S>> => List::AsTrait<S>`
    introduces a fresh coordinate `S` and maps `S -> T` via the explicit `=>`
    result type (`sigma` substitution).
  - If `=>` is omitted, the constructor's type coordinates map positionally to
    the domain's parameters.
- **Self-references**: Inside constructor field bounds, `Dom::AsTrait`,
  `Dom::AsType`, and `Dom::Gate` are automatically rewritten to `super::AsTrait`,
  `super::AsType`, and `super::Gate` inside `intro`, `elim`, and `conv`.
- **Recursive fields**: Any field whose raw bound starts with `Dom::AsTrait` is
  recognized as recursive and receives an inductive-hypothesis parameter
  `IH_{field}` in `Matcher` and a recursive `<field as HasElim>::Elim<M>` call
  in `conv`.
- **Ordinary Rust fields**: A field may carry a plain Rust trait bound
  (`Wrapped<T, X: core::fmt::Debug>`); it is matched like any other field.
- **Empty `zenum`s**: `zenum Void {}` is valid; `intro` is empty and `Matcher`
  has only `type Motive`.

---

## 2. What `zenum` Emits

A `zenum` emits a single `pub mod Dom` following the uniform four-position
contract:

1. **`pub mod formation`** (+ `pub use formation::{AsType, Gate};`):
   - `pub(super) mod seal { pub trait Sealed {} }`
   - `pub trait Gate: seal::Sealed {}`
   - `pub struct AsType<Params...>` (unit struct when parameterless;
     `PhantomData<fn() -> Tuple>` when parameterized) + `impl Type for AsType`.
2. **`pub mod intro`** (+ `pub use intro::{Ctor1, Ctor2, ...};`):
   - For each constructor: `pub struct Ctor<...>`, `impl seal::Sealed`,
     `impl Gate`, and `impl InferType { type Type = AsType<ret_coords>; }`.
3. **`pub mod elim`** (+ `pub use elim::{HasElim, Matcher, Motive};`) —
   exactly three traits:
   - `pub trait Motive<Params...> { type Idx_k: Bound_k; ... type At<P: HasElim<Params..., Idx = Self::Idx, ...>>: Type; }`
     (an unbounded index gives a bare `type Idx_k;`)
   - `pub trait Matcher<Params...>`: carries `type Motive<Idx...>: Motive<Params..., Idx... = Idx...>;`
     plus **one inlined GAT arm per constructor** whose parameters are all
     constructor fields first, followed by all inductive hypotheses `IH_{field}`.
   - `pub trait HasElim<Params...>: Sized { type Idx_k: Bound_k; ... type Elim<M: Matcher<Params...>>: TypeCheck<<M::Motive<Self::Idx...> as Motive<Params...>>::At<Self>>; }`
4. **Module-root point judgement**:
   - `pub trait AsTrait<Params...>: Gate + TypeCheck<AsType<Params...>> + HasElim<Params...> {}`
   - Blanket `impl<Params..., Term: Gate + TypeCheck<AsType<Params...>> + HasElim<Params...>> AsTrait<Params...> for Term {}`
5. **`pub mod conv`**:
   - For each constructor: `impl HasElim<ret_coords> for Ctor<...> { type Elim<M: Matcher<...>> = M::Ctor<fields..., recursive_elims...>; }`.

The module ends with the lowered items of every `impl Dom { ... }` block
declared in the same `program!` block (§6): associated `zfn` modules,
`[pub] macro_rules!` macros, and pass-through Rust items.

---

## 3. How Computation and Exhaustiveness Work Together via `Matcher`

Every `match <scrut_expr> as Dom::AsTrait<TArgs...> { ... }` inside a `zfn`
lowers to a child module `pub mod _match_k` whose `Matcher` directly drives
computation — there is no separate `_match_k_check` witness or `Unit::Tt`
dummy:

```rust
#[doc(hidden)]
pub mod _match_0 {
    use super::__fn::*;
    use super::__scope;
    use super::__fn;

    pub trait Input { type B: Nat::AsTrait; }
    pub trait ImplCompute: Input { type _Ret: Nat::AsTrait; }
    pub trait Domain: Input { type Out: Nat::AsTrait; }
    pub struct DomainAsType;
    impl Type for DomainAsType {}

    pub struct ArmZero<B>(::core::marker::PhantomData<fn() -> B>);
    impl<B> InferType for ArmZero<B> { type Type = DomainAsType; }
    impl<B: Nat::AsTrait> Input for ArmZero<B> { type B = B; }
    impl<B: Nat::AsTrait> ImplCompute for ArmZero<B> { type _Ret = B; }
    impl<B: Nat::AsTrait> Domain for ArmZero<B> where Self: ImplCompute {
        type Out = <Self as ImplCompute>::_Ret;
    }

    pub struct ArmSucc<B, K, IH_K>(::core::marker::PhantomData<fn() -> (B, K, IH_K)>);
    /* InferType, Input, ImplCompute, Domain for ArmSucc ... */

    pub struct Motive;
    impl Nat::Motive for Motive {
        type At<__At: Nat::HasElim> = DomainAsType;
    }

    pub struct Matcher<B>(::core::marker::PhantomData<fn() -> B>);
    impl<B: Nat::AsTrait> Nat::Matcher for Matcher<B> {
        type Motive = Motive;
        type Zero = ArmZero<B>;
        type Succ<K: Nat::AsTrait, IH_K: TypeCheck<DomainAsType>> = ArmSucc<B, K, IH_K>;
    }
}
```

An impossible arm written `Ctor<...> => !` emits `Arm{Ctor}` + `InferType` +
`Input` + the `Matcher` entry, but omits `ImplCompute` and `Domain`: the match
stays exhaustive while any call reaching that arm fails cleanly with `E0277`
(`Arm{Ctor}: Domain` not satisfied).

### What rustc enforces through `_match_k`

| Error in surface `match` | Where rustc catches it | Rustc code |
|---|---|---|
| Missing constructor arm | `impl Dom::Matcher for _match_k::Matcher` | `E0046` (`missing: \`Ctor\``) |
| Unknown constructor name | `impl Dom::Matcher for _match_k::Matcher` | `E0437` + `E0277` |
| Wrong field bound (e.g. `Head: Nat::AsTrait` on polymorphic `List::AsTrait<T>`) | GAT bound check on `Matcher::Cons` | `E0271` (+ `E0284`) |
| Duplicate / overlapping arm | Trait coherence on `impl Input for Arm{Ctor}` | `E0119` |
| Arm RHS returns wrong type | `type _Ret: Ret;` on `impl ImplCompute for Arm{Ctor}` | `E0277` / `E0271` |
| Reaching an impossible `=> !` arm | `Arm{Ctor}: Domain` unsatisfied | `E0277` |
| False ATB index binding on indexed `match` | `_scrut_atb_check` in `_match_k` | `E0271` |
| Downstream rogue `impl Dom::Gate` | Sealed `formation::seal::Sealed` | `E0277` (or `E0603` if naming `seal`) |

### Polymorphic matches and `DomainAsType`

When matching on a polymorphic domain such as `List::AsTrait<T>` where `T: Type`
is in scope, `Motive<T>` and `Matcher<T, Captures...>` are parameterized over
`T: Type` (and any captured variables), while `DomainAsType` is always a
zero-generic local type former.

When matching on a concrete specialization like `List::AsTrait<Nat::AsType>`
(e.g. `DoubleAll`), the arm may narrow `Head: Nat::AsTrait` (instead of
`Head: TypeCheck<Nat::AsType>`). Inside `_match_k::Matcher`, the GAT arm maps
`Head: Nat::AsTrait` to `Head: TypeCheck<Nat::AsType>` to match
`List::Matcher<Nat::AsType>::Cons`, while `impl ImplCompute for ArmCons`
retains `Head: Nat::AsTrait`. (See `docs/driver.md` for how `du-t3-driver`
closes `InferType` and checks arm-bound narrowing.)

### Fields bounded by another domain's `AsTrait`

A constructor field that is itself bounded by an `AsTrait` — `Fin`'s
`FZero<K: Nat::AsTrait>`, `Expr`'s `LitNat<N: Nat::AsTrait>` — is restated
verbatim in `Matcher` (`type FZero<K: Nat::AsTrait> = ArmFZero<...>;`), because
the domain's own `Matcher` GAT forms `Nat::Succ<K>` from that field and needs
the bound. The `TypeCheck<Dom::AsType>` mapping above applies only to the
narrowing case, where the field is declared `TypeCheck<T>` and the scrutinee
type supplies `Dom::AsType` for `T`:

```rust
du_t3::program! {
    /// The `FSucc` layers of a bounded index.
    zfn FinDepth<I: Fin::AsTrait>: Nat::AsTrait {
        use Fin::intro::*;
        match I as Fin::AsTrait<N: Nat::AsTrait = I::N> {
            FZero<K: Nat::AsTrait> => Nat::Zero,
            FSucc<Prev: Fin::AsTrait> => Nat::Succ<FinDepth::Call<Prev>>,
        }
    }
}
```

### Indexed matches

For an ATB-indexed domain, `_match_k::Motive` is a family over the indices, so
`Motive<Params..., Idx...>` and `Matcher`'s `Motive<Idx...>` GAT declare one
parameter per bound index. Each parameter carries exactly the bound written on
the corresponding index binding — nothing is inferred from the written value:

- `Idx: Bound = Expr` bounds the parameter with that `Bound`.
- `Idx = Expr` leaves the parameter unbounded.

`{Dom}::Motive` itself then checks whatever bound it declares on its own
`type Idx` against `_match_k::Motive`'s `type Idx = Idx`, so a binding is
written the way its index was declared. Matching
`Vec::AsTrait<T, N: Nat::AsTrait = V::N>` emits:

```rust
#[doc(hidden)]
pub mod _match_0 {
    /* Input, ImplCompute, Domain, InDomain, DomainAsType, ArmVNil, ArmVCons ... */

    pub struct Motive<T, N>(::core::marker::PhantomData<fn() -> (T, N)>);
    impl<T: Type, N: Nat::AsTrait> Vec::Motive<T> for Motive<T, N> {
        type N = N;
        type At<__At: Vec::HasElim<T, N = Self::N>> = DomainAsType;
    }

    pub struct Matcher<T>(::core::marker::PhantomData<fn() -> T>);
    impl<T: Type> Vec::Matcher<T> for Matcher<T> {
        type Motive<N: Nat::AsTrait> = Motive<T, N>;
        type VNil = ArmVNil<T>;
        type VCons<Head: TypeCheck<T>, Tail: Vec::AsTrait<T>, IH_Tail: TypeCheck<DomainAsType>> =
            ArmVCons<T, Head, Tail, IH_Tail>;
    }
}
```

For an index declared unbounded (`zenum TagBox<T: Type>: <Tag> -> Type`, so
`type Tag;` on `TagBox::Motive<T>`), the binding is written unbounded too —
`match B as TagBox::AsTrait<T, Tag = B::Tag>` — and the same witness shape drops
both bounds (`impl<T: Type, Tag> TagBox::Motive<T> for Motive<T, Tag>` and
`type Motive<Tag> = Motive<T, Tag>;`). Writing a bounded index without its bound
fails in the witness with `E0277`, where rustc names the declared bound
(`required by a bound in \`Vec::Motive::N\``).

---

## 4. Common `zenum` Examples and Their Emissions

### 4.1 `Nat` (parameterless recursive)

**Surface syntax:**
```rust
du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }
}
```

**Emitted Rust:**
```rust
pub mod Nat {
    use super::*;

    pub mod formation {
        use super::*;

        pub(super) mod seal {
            pub trait Sealed {}
        }

        pub trait Gate: seal::Sealed {}

        pub struct AsType;
        impl Type for AsType {}
    }
    pub use formation::{AsType, Gate};

    pub mod intro {
        use super::formation::seal;
        use super::*;

        pub struct Zero;
        impl seal::Sealed for Zero {}
        impl Gate for Zero {}
        impl InferType for Zero {
            type Type = AsType;
        }

        pub struct Succ<N: super::AsTrait>(::core::marker::PhantomData<fn() -> N>);
        impl<N: super::AsTrait> seal::Sealed for Succ<N> {}
        impl<N: super::AsTrait> Gate for Succ<N> {}
        impl<N: super::AsTrait> InferType for Succ<N> {
            type Type = AsType;
        }
    }
    pub use intro::{Zero, Succ};

    pub mod elim {
        use super::*;

        pub trait Motive {
            type At<P: HasElim>: Type;
        }

        pub trait Matcher {
            type Motive: Motive;
            type Zero: TypeCheck<<Self::Motive as Motive>::At<Zero>>;
            type Succ<
                N: super::AsTrait,
                IH_N: TypeCheck<<Self::Motive as Motive>::At<N>>,
            >: TypeCheck<<Self::Motive as Motive>::At<Succ<N>>>;
        }

        pub trait HasElim: Sized {
            type Elim<M: Matcher>: TypeCheck<<M::Motive as Motive>::At<Self>>;
        }
    }
    pub use elim::{HasElim, Matcher, Motive};

    pub trait AsTrait: Gate + TypeCheck<AsType> + HasElim {}
    impl<Term: Gate + TypeCheck<AsType> + HasElim> AsTrait for Term {}

    pub mod conv {
        use super::*;

        impl HasElim for Zero {
            type Elim<M: Matcher> = M::Zero;
        }

        impl<N: super::AsTrait> HasElim for Succ<N> {
            type Elim<M: Matcher> = M::Succ<N, <N as HasElim>::Elim<M>>;
        }
    }
}
```

### 4.2 `Mode` (finite non-recursive tag enum)

**Surface syntax:**
```rust
du_t3::program! {
    zenum Mode {
        Fast,
        Safe,
    }
}
```

**Key emitted differences from `Nat`:**
- `intro` defines bare zero-sized unit structs `Fast` and `Safe` (no `PhantomData`).
- `Matcher` has zero-parameter associated types `type Fast: TypeCheck<...>;` and
  `type Safe: TypeCheck<...>;`.
- `conv` reduces `<Fast as HasElim>::Elim<M> = M::Fast` and
  `<Safe as HasElim>::Elim<M> = M::Safe`.

### 4.3 `List<T: Type>` (polymorphic recursive)

**Surface syntax:**
```rust
du_t3::program! {
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
    }
}
```

**Emitted Rust (key sections):**
```rust
pub mod List {
    use super::*;

    pub mod formation {
        use super::*;
        pub(super) mod seal { pub trait Sealed {} }
        pub trait Gate: seal::Sealed {}
        pub struct AsType<T: Type>(::core::marker::PhantomData<fn() -> T>);
        impl<T: Type> Type for AsType<T> {}
    }
    pub use formation::{AsType, Gate};

    pub mod intro {
        use super::formation::seal;
        use super::*;

        pub struct Nil<T: Type>(::core::marker::PhantomData<fn() -> T>);
        impl<T: Type> seal::Sealed for Nil<T> {}
        impl<T: Type> Gate for Nil<T> {}
        impl<T: Type> InferType for Nil<T> { type Type = AsType<T>; }

        pub struct Cons<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>>(
            ::core::marker::PhantomData<fn() -> (T, Head, Tail)>,
        );
        impl<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>> seal::Sealed
            for Cons<T, Head, Tail> {}
        impl<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>> Gate
            for Cons<T, Head, Tail> {}
        impl<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>> InferType
            for Cons<T, Head, Tail>
        {
            type Type = AsType<T>;
        }
    }
    pub use intro::{Nil, Cons};

    pub mod elim {
        use super::*;

        pub trait Motive<T: Type> {
            type At<P: HasElim<T>>: Type;
        }

        pub trait Matcher<T: Type> {
            type Motive: Motive<T>;
            type Nil: TypeCheck<<Self::Motive as Motive<T>>::At<Nil<T>>>;
            type Cons<
                Head: TypeCheck<T>,
                Tail: super::AsTrait<T>,
                IH_Tail: TypeCheck<<Self::Motive as Motive<T>>::At<Tail>>,
            >: TypeCheck<<Self::Motive as Motive<T>>::At<Cons<T, Head, Tail>>>;
        }

        pub trait HasElim<T: Type>: Sized {
            type Elim<M: Matcher<T>>: TypeCheck<<M::Motive as Motive<T>>::At<Self>>;
        }
    }
    pub use elim::{HasElim, Matcher, Motive};

    pub trait AsTrait<T: Type>: Gate + TypeCheck<AsType<T>> + HasElim<T> {}
    impl<T: Type, Term: Gate + TypeCheck<AsType<T>> + HasElim<T>> AsTrait<T> for Term {}

    pub mod conv {
        use super::*;

        impl<T: Type> HasElim<T> for Nil<T> {
            type Elim<M: Matcher<T>> = M::Nil;
        }

        impl<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>> HasElim<T>
            for Cons<T, Head, Tail>
        {
            type Elim<M: Matcher<T>> = M::Cons<Head, Tail, <Tail as HasElim<T>>::Elim<M>>;
        }
    }
}
```

### 4.4 `Tree<T: Type>` (multi-recursive fields-then-IHs ordering)

**Surface syntax:**
```rust
du_t3::program! {
    zenum Tree<T: Type> {
        Leaf<T, Val: TypeCheck<T>>,
        Node<T, Left: Tree::AsTrait<T>, Right: Tree::AsTrait<T>>,
    }
}
```

Notice the **fields first, then IHs** parameter ordering on `Matcher::Node` and
its exact mirror in `conv`:

```rust
// Inside `Tree::elim::Matcher<T>`:
type Node<
    Left: super::AsTrait<T>,
    Right: super::AsTrait<T>,
    IH_Left: TypeCheck<<Self::Motive as Motive<T>>::At<Left>>,
    IH_Right: TypeCheck<<Self::Motive as Motive<T>>::At<Right>>,
>: TypeCheck<<Self::Motive as Motive<T>>::At<Node<T, Left, Right>>>;

// Inside `Tree::conv`:
impl<T: Type, Left: super::AsTrait<T>, Right: super::AsTrait<T>> HasElim<T>
    for Node<T, Left, Right>
{
    type Elim<M: Matcher<T>> = M::Node<
        Left,
        Right,
        <Left as HasElim<T>>::Elim<M>,
        <Right as HasElim<T>>::Elim<M>,
    >;
}
```

### 4.5 `Vec<T: Type>: <N: Nat::AsTrait> -> Type` (ATB-indexed GADT)

**Surface syntax:**
```rust
du_t3::program! {
    zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
            => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
    }
}
```

**Emitted Rust (key sections):**
```rust
pub mod Vec {
    use super::*;

    pub mod formation {
        use super::*;
        pub(super) mod seal { pub trait Sealed {} }
        pub trait Gate: seal::Sealed {}
        pub struct AsType<T: Type, N: Nat::AsTrait>(
            ::core::marker::PhantomData<fn() -> (T, N)>,
        );
        impl<T: Type, N: Nat::AsTrait> Type for AsType<T, N> {}
    }
    pub use formation::AsType;

    pub mod intro {
        use super::formation::{seal, Gate};
        use super::*;

        pub struct VNil<T: Type>(::core::marker::PhantomData<fn() -> T>);
        impl<T: Type> InferType for VNil<T> { type Type = AsType<T, Nat::Zero>; }

        /// `NPrev` desugars to `Tail::N`; no redundant `K` param needed.
        pub struct VCons<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>>(
            ::core::marker::PhantomData<fn() -> (T, Head, Tail)>,
        );
        impl<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>> InferType
            for VCons<T, Head, Tail>
        {
            type Type = AsType<T, Nat::Succ<Tail::N>>;
        }
    }
    pub use intro::{VNil, VCons};

    pub mod elim {
        use super::*;

        pub trait Motive<T: Type> {
            type N: Nat::AsTrait;
            type At<P: HasElim<T, N = Self::N>>: Type;
        }

        pub trait Matcher<T: Type> {
            type Motive<N: Nat::AsTrait>: Motive<T, N = N>;
            type VNil: TypeCheck<<Self::Motive<Nat::Zero> as Motive<T>>::At<VNil<T>>>;
            type VCons<
                Head: TypeCheck<T>,
                Tail: super::AsTrait<T>,
                IH_Tail: TypeCheck<<Self::Motive<Tail::N> as Motive<T>>::At<Tail>>,
            >: TypeCheck<<Self::Motive<Nat::Succ<Tail::N>> as Motive<T>>::At<VCons<T, Head, Tail>>>;
        }

        pub trait HasElim<T: Type>: Sized {
            type N: Nat::AsTrait;
            type Elim<__M: Matcher<T>>: TypeCheck<<__M::Motive<Self::N> as Motive<T>>::At<Self>>;
        }
    }
    pub use elim::{HasElim, Matcher, Motive};

    pub trait AsTrait<T: Type>:
        formation::Gate + HasElim<T> + TypeCheck<AsType<T, Self::N>> + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>
    {}
    impl<
        T: Type,
        Term: formation::Gate + HasElim<T> + TypeCheck<AsType<T, Term::N>> + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>,
    > AsTrait<T> for Term {}

    pub mod conv {
        use super::*;

        impl<T: Type> HasElim<T> for VNil<T> {
            type N = Nat::Zero;
            type Elim<__M: Matcher<T>> = __M::VNil;
        }

        impl<T: Type, Head: TypeCheck<T>, Tail: super::AsTrait<T>> HasElim<T>
            for VCons<T, Head, Tail>
        {
            type N = Nat::Succ<Tail::N>;
            type Elim<__M: Matcher<T>> = __M::VCons<Head, Tail, <Tail as HasElim<T>>::Elim<__M>>;
        }
    }
}
```

---

## 5. Using a `zenum` in `match`

Inside any `zfn`, a `match` names the scrutinee expression; its domain point
judgement (`as Dom::AsTrait<TArgs...>`) may be omitted when the scrutinee is an
in-scope variable, in which case the variable's own bound is inherited:

```rust
du_t3::program! {
    /// Direct parameter match on a polymorphic `zenum`:
    zfn MirrorTree<T: Type, Tr: Tree::AsTrait<T>>: Tree::AsTrait<T> {
        use Tree::*;
        match Tr as Tree::AsTrait<T> {
            Leaf<T, Val: TypeCheck<T>> => Leaf<T, Val>,
            Node<T, Left: Tree::AsTrait<T>, Right: Tree::AsTrait<T>> =>
                Node<T, MirrorTree::Call<T, Right>, MirrorTree::Call<T, Left>>,
        }
    }

    /// Match on a concrete specialization (`List<Nat>`):
    zfn DoubleAll<L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, Double::Call<Head>, DoubleAll::Call<Tail>>,
        }
    }

    /// Match on an arbitrary expression scrutinee:
    zfn IsDoubleZero<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::*;
        match Double::Call<N> as Nat::AsTrait {
            Zero => Mode::Fast,
            Succ<K: Nat::AsTrait> => Mode::Safe,
        }
    }
    /// Match on an ATB-indexed `zenum` (`Vec<T>: <N: Nat::AsTrait> -> Type`):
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
}
```

### Inferred scrutinee types

When the scrutinee is a bare in-scope variable — a `zfn` parameter, an
arm-pattern binding, or a `let` binding — the `as Dom::AsTrait<...>` annotation
can be dropped; the match inherits the variable's bound verbatim:

```rust
du_t3::program! {
    /// `match L` inherits `L: List::AsTrait<Nat::AsType>`, and the nested
    /// `match Tail` inherits `Tail: List::AsTrait<Nat::AsType>` from the arm.
    zfn DoubleAll<L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, Double::Call<Head>, DoubleAll::Call<Tail>>,
        }
    }

    /// Matching an arm binding: `K` is bound by the `Succ` pattern.
    zfn IsOne<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        use Mode::intro::*;
        match N {
            Zero => Safe,
            Succ<K: Nat::AsTrait> => match K {
                Zero => Fast,
                Succ<J: Nat::AsTrait> => Safe,
            },
        }
    }
}
```

A compound expression still needs the explicit form (`match Double::Call<N> as
Nat::AsTrait`); omitting it is a spanned `compile_error!`. For ATB-indexed
domains, an inherited bound that carries no index binding (`V: Vec::AsTrait<T>`)
does not satisfy `du-t3-driver`'s Phase 2A rule: write the index explicitly
(`match V as Vec::AsTrait<T, N = ...>`).

Pattern constructors may be written unqualified (`Zero`, `Cons`, when brought
into scope via `use Nat::*;`) or qualified (`Nat::Zero`, `List::Cons`).
When matching an ATB-indexed `zenum` inside `du_t3::program!`, every declared index must
be bound via `Idx [: Bound] = Expr`; `du-t3-driver` enforces this rule in
Phase 2A. Write each binding the way its index was declared (§3): an index
declared with a bound keeps it (`N: Nat::AsTrait = V::N`), and an index
declared unbounded is bound without one (`Tag = B::Tag` for
`zenum TagBox<T: Type>: <Tag> -> Type`). Nothing is inferred from the written
value — `Motive`'s own `type Idx` declaration is what checks the binding — so a
bounded index written without its bound fails in the witness with `E0277`.

---

## 6. Attaching Items to a `zenum`: `impl Dom { ... }`

A `zenum` collects the items of every `impl Dom { ... }` block declared in
the **same** `du_t3::program!` block. The items merge into `pub mod Dom` in
declaration order, after the uniform ABI, so operations, literals, and
runtime helpers live under the domain's name:

```rust
du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    impl Nat {
        /// Peano literal: `Nat::lit!(4)`.
        pub macro_rules! lit {
            ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
        }

        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }

        /// Runtime reification of a Peano numeral.
        pub trait ToUsize {
            /// The numeral as a `usize`.
            fn to_usize() -> usize;
        }
        impl ToUsize for Zero {
            fn to_usize() -> usize {
                0
            }
        }
        impl<N: Nat::AsTrait + ToUsize> ToUsize for Succ<N> {
            fn to_usize() -> usize {
                1 + N::to_usize()
            }
        }

        /// Reifies a Peano numeral at runtime.
        pub fn to_usize<N: Nat::AsTrait + ToUsize>() -> usize {
            N::to_usize()
        }
    }
}

type Four = Nat::lit!(4);
```

Three kinds of items are allowed:

- **`[pub] macro_rules! name { ... }`**: `Dom::name!(...)` is usable crate-wide;
  with `pub` it is exported and callable from other crates (`Nat::lit!(4)`).
  The paths written in the macro body resolve at the call site.
- **Associated `zfn` / `zfn as Sig`**: ordinary clause-functions whose module
  is nested in `Dom`. In their parameter list `Self` denotes the receiver:
  `Self` is `__Self: Dom::AsTrait<target_args...>`, `Self<N = ...>` refines
  an index, and `Self: Bound` gives an explicit bound. See `docs/zfn.md` §9.
- **Ordinary Rust items** (`pub fn`, `const`, `type`, `trait`, `impl`, ...):
  passed through verbatim.

`impl`-level parameters and domain arguments instantiate the receiver:
`impl<T: Type> Vec<T> { zfn Length<Self>: Nat::AsTrait { Self::N } }` gives
`Vec::Length::Call<T, V>` with `__Self: Vec::AsTrait<T>`, and the `impl`
parameters are prepended to every associated `zfn` telescope.

An `impl` block whose target is not a `zenum` or `zstruct` of the same
`program!` block (a `zfn`, a domain from another block, or an upstream
domain) is rejected on the target name:

```rust,compile_fail
du_t3::program! {
    impl Missing {
        pub const NAME: &'static str = "Missing";
    }
}
```
