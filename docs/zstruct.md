# `zstruct` — Record Domains & Runtime Bridging

A `zstruct` defines a sealed record domain that combines **type-level fields**
(`type`), **compile-time constants** (`const`), and **runtime functions** (`fn`)
in one uniform DTT domain. Every `zstruct` satisfies the same
`{formation, intro, elim, conv}` + `AsTrait` contract as a `zenum`, so records
can be passed to `zfn`s, stored inside `zenum`s (like `List<Pair<Nat, Nat>>`),
matched on, and projected at both type level and runtime.

---

## 1. Abstract Syntax

```ebnf
zstruct     ::= doc_attr* "zstruct" Ident generics? where_clause? "{" struct_item* "}"
generics    ::= "<" generic ("," generic)* ","? ">"
generic     ::= lifetime (":" lifetime)?
              | Ident (":" bound)?        (* the bound may be omitted: `<T>` *)
lifetime    ::= "'" Ident
where_clause ::= "where" predicate ("," predicate)*
struct_item ::= doc_attr* (
                  "type"  Ident ":" bound ";"
                | "const" Ident ":" rust_ty ";"
                | "fn"    Ident "(" fn_params? ")" ("->" rust_ty)? (";" | "{" body "}")
                )
```

### Rules

- **Parameters**: Optional `<T1: Type, T2: Type, ...>` domain parameters. A
  bound may be any ordinary Rust trait bound (`<T: Clone>`) or omitted
  entirely (`<T>`); only `: Type` parameters are DTT type arguments.
- **Lifetimes**: Lifetime parameters (`'a`, `'a: 'b`) may precede the type
  parameters (`zstruct Borrowed<'a>`). They are emitted before type parameters
  on every item (`AsType<'a, ...>`, `AsTrait<'a, ...>`, `AsDynTrait<'a, ...>`,
  `Interface<'a, ...>`, `Data<'a, ...>`, `Motive`, `Matcher`, `HasElim`, and the
  projections), so a record can hold and return a borrow (`fn get(&self) ->
  &'a str`). Inside `PhantomData`, a lifetime is spelled `&'a ()`.
- **`where` clause**: An optional `where ...` after the parameters is a
  well-formedness precondition on the domain's parameters; it rides every
  parameterized item of the domain and is therefore checked at every use site
  (see §5).
- **Items**: Any mix of `type`, `const`, and `fn` items:
  - `type` items may carry DTT bounds (`TypeCheck<T1>`, `Mode::AsTrait`),
    ordinary Rust trait bounds (`Entity + ?Sized`), or dependent `Self::`
    references (`type S: SuperType<Self::E>;`).
  - `const` items may reference `Self::` associated types (e.g.,
    `const GENERATOR: Self::Generator;`).
  - `fn` parameters must be named (`fn foo(x: usize) -> usize;`) so the
    generated `AsTrait` impl can forward the call cleanly.
  - `fn` items take an optional receiver: `&self`, `&mut self`, `self`,
    `mut self`, `&'a self`, or `&'a mut self`. A receiver forwards through the
    stored value (`self.0.foo(...)`); a receiverless associated `fn` forwards
    through the witness type (`I::foo(...)`).
  - `fn` items may supply a **default body** (`fn foo(&self) -> String { ... }`).
    The body is emitted on `Interface`, so an `impl Dom::Interface for MyType`
    inherits it unless it overrides it; `AsTrait` always re-declares the
    signature and forwards through the witness, so `Data<MyType>` calls the
    concrete implementation (defaulted or overridden).

---

## 2. What `zstruct` Emits

A `zstruct` emits a `pub mod Dom` with the uniform domain contract plus
item-forwarding `AsTrait` and top-level type projections:

### Example: `Pair<T1: Type, T2: Type>`

**Surface syntax:**
```rust
du_t3::program! {
    zstruct Pair<T1: Type, T2: Type> {
        type Fst: TypeCheck<T1>;
        type Snd: TypeCheck<T2>;
    }
}
```

**Emitted Rust:**
```rust
pub mod Pair {
    use super::*;

    pub mod formation {
        use super::*;
        pub(super) mod seal { pub trait Sealed {} }
        pub trait Gate: seal::Sealed {}
        pub struct AsType<T1: Type, T2: Type>(
            ::core::marker::PhantomData<fn() -> (T1, T2)>,
        );
        impl<T1: Type, T2: Type> Type for AsType<T1, T2> {}
    }
    pub use formation::{AsType, Gate};

    pub mod intro {
        use super::formation::seal;
        use super::*;

        /// Open interface: users (or `_struct_k` literals) implement this.
        pub trait Interface<T1: Type, T2: Type> {
            type Fst: TypeCheck<T1>;
            type Snd: TypeCheck<T2>;
        }

        /// Sealed canonical carrier wrapping any `Interface` witness `I`.
        /// The stored value is public; when `I` is a ZST the carrier is
        /// zero-sized, so pure type-level records keep zero overhead.
        #[repr(transparent)]
        pub struct Data<T1: Type, T2: Type, I: Interface<T1, T2>>(
            pub I,
            ::core::marker::PhantomData<fn() -> (T1, T2, I)>,
        );
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> Data<T1, T2, I> {
            pub const fn new(inner: I) -> Self { Self(inner, ::core::marker::PhantomData) }
            pub fn into_inner(self) -> I { self.0 }
            pub fn as_inner(&self) -> &I { &self.0 }
            pub fn as_inner_mut(&mut self) -> &mut I { &mut self.0 }
        }
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> seal::Sealed for Data<T1, T2, I> {}
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> Gate for Data<T1, T2, I> {}
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> InferType for Data<T1, T2, I> {
            type Type = AsType<T1, T2>;
        }
    }
    pub use intro::{Data, Interface};

    pub mod elim {
        use super::*;

        pub trait Motive<T1: Type, T2: Type> {
            type At<P: HasElim<T1, T2>>: Type;
        }

        pub trait Matcher<T1: Type, T2: Type> {
            type Motive: Motive<T1, T2>;
            type Data<I: Interface<T1, T2>>: TypeCheck<
                <Self::Motive as Motive<T1, T2>>::At<Data<T1, T2, I>>,
            >;
        }

        pub trait HasElim<T1: Type, T2: Type>: Sized {
            type Elim<__M: Matcher<T1, T2>>: TypeCheck<
                <__M::Motive as Motive<T1, T2>>::At<Self>,
            >;
        }
    }
    pub use elim::{HasElim, Matcher, Motive};

    /// Point judgement: sealed `Gate` + `TypeCheck<AsType>` + `HasElim` + all items.
    pub trait AsTrait<T1: Type, T2: Type>:
        Gate + TypeCheck<AsType<T1, T2>> + HasElim<T1, T2>
    {
        type Fst: TypeCheck<T1>;
        type Snd: TypeCheck<T2>;
    }

    /// Items project directly through the `Interface` witness `I`.
    impl<T1: Type, T2: Type, I: Interface<T1, T2>> AsTrait<T1, T2> for Data<T1, T2, I> {
        type Fst = I::Fst;
        type Snd = I::Snd;
    }

    pub mod conv {
        use super::*;

        impl<T1: Type, T2: Type, I: Interface<T1, T2>> HasElim<T1, T2> for Data<T1, T2, I> {
            type Elim<__M: Matcher<T1, T2>> = __M::Data<I>;
        }
    }

    /// Top-level projection aliases — one per `type` field.
    pub type Fst<T1: Type, T2: Type, D: AsTrait<T1, T2>> = <D as AsTrait<T1, T2>>::Fst;
    pub type Snd<T1: Type, T2: Type, D: AsTrait<T1, T2>> = <D as AsTrait<T1, T2>>::Snd;
}
```

### Example with runtime `const` and `fn`: `Config`

```rust
du_t3::program! {
    zstruct Config {
        type Tag: Mode::AsTrait;
        const MAX_RETRIES: usize;
        fn label() -> &'static str;
    }
}
```

In `Config::AsTrait`'s forwarding impl on `Config::Data<I>`:
```rust
impl<I: Interface> AsTrait for Data<I> {
    type Tag = I::Tag;
    const MAX_RETRIES: usize = I::MAX_RETRIES;
    fn label() -> &'static str {
        I::label()
    }
}
```

### Stateful runtime records and `AsDynTrait`

`Data` stores a real value `I`, so a `zstruct` can be both a type-level record
and a stateful runtime handle. Instance methods forward through `self.0`, and
default bodies on `Interface` are inherited by witnesses:

```rust
du_t3::program! {
    zstruct Handler {
        const ID: usize;
        fn kind() -> &'static str;
        fn describe(&self) -> String { String::from("a handler") }
        fn label(&self) -> String { format!("handler-{}", Self::ID) }
        fn bump(&mut self, by: usize) -> usize;
        fn consume(self) -> usize;
    }
}

struct Counter { hits: usize, id: usize }
impl Handler::Interface for Counter {
    const ID: usize = 42;
    fn kind() -> &'static str { "counter" }
    fn bump(&mut self, by: usize) -> usize { self.hits += by; self.hits }
    fn consume(self) -> usize { self.hits }
}

let mut h = Handler::Data::new(Counter { hits: 0, id: 7 });
assert_eq!(h.describe(), "a handler");     // inherited default body
assert_eq!(h.label(), "counter-7");        // overridden body
assert_eq!(h.bump(3), 3);                  // &mut self through `self.0`
assert_eq!(h.hits, 3);                     // Deref to the stored value
```

Every `zstruct` also emits `pub trait AsDynTrait<Lifetimes..., Params...>` next
to `AsTrait`, containing each **dyn-compatible** method — a `&self` /
`&mut self` / `&'a self` / `&'a mut self` method with no generic parameters
whose signature never mentions `Self`. A blanket impl
`impl<..., __T: AsTrait<...>> AsDynTrait<...> for __T` makes every point
(including `Data<...>`) dispatchable through a trait object:

```rust
let handlers: Vec<Box<dyn Handler::AsDynTrait>> = vec![
    Box::new(Handler::Data::new(Counter { hits: 0, id: 1 })),
    Box::new(Handler::Data::new(OtherHandler)),
];
```

`AsDynTrait` deliberately has no `Sized` supertrait, no associated types, and
no associated consts, so `&dyn Dom::AsDynTrait<...>` and
`Box<dyn Dom::AsDynTrait<...>>` are guaranteed object-safe. Receiverless
associated `fn`s, by-value `self` methods, generic methods
(`fn foo<T>(&self, x: T)`), and signatures mentioning `Self` stay off
`AsDynTrait`; calling one on a trait object is a normal `E0599`.

---

## 3. Manual Instantiation in Plain Rust

Because `Dom::Gate` is sealed, external code cannot write
`impl Dom::AsTrait for MyType {}` directly. Instead, normal Rust code constructs
a term of a `zstruct` domain in **two steps**:

1. Define a zero-sized witness type and implement `Dom::Interface<TArgs...>` for
   it.
2. Wrap the witness in `Dom::Data<TArgs..., MyWitness>`.

```rust
use du_t3::prelude::*;
use my_crate::{Config, Mode, Nat, Pair};

/// 1. Implement `Config::Interface` on a witness struct.
struct ProductionWitness;
impl Config::Interface for ProductionWitness {
    type Tag = Mode::Safe;
    const MAX_RETRIES: usize = 5;
    fn label() -> &'static str {
        "production"
    }
}

/// 2. Wrap it in `Config::Data<...>` to obtain a `Config::AsTrait` term.
type ProductionConfig = Config::Data<ProductionWitness>;

/// Parameterized example: `Pair<Nat, Config>`.
struct NatConfigPairWitness;
impl Pair::Interface<Nat::AsType, Config::AsType> for NatConfigPairWitness {
    type Fst = Nat::Succ<Nat::Zero>;
    type Snd = ProductionConfig;
}
type NatConfigPair = Pair::Data<Nat::AsType, Config::AsType, NatConfigPairWitness>;
```

`ProductionConfig` automatically implements `Config::Gate`, `InferType<Type = Config::AsType>`,
`TypeCheck<Config::AsType>`, `Config::HasElim`, and `Config::AsTrait`.
Omitting a required `type`/`const`/`fn` item on `ProductionWitness` fails with
`E0046` (items with a default body are inherited); supplying an ill-typed
`type` field fails with `E0277` + `E0271`.

A witness may carry runtime state. Construct its carrier with `Data::new`
(`Deref` / `DerefMut`, `as_inner`, and `into_inner` expose the stored value):

```rust
struct CounterWitness { hits: usize }
impl Handler::Interface for CounterWitness { /* ... */ }

let mut h = Handler::Data::new(CounterWitness { hits: 0 });
h.bump(2);                    // AsTrait method (needs `Handler::AsTrait` in scope)
let stored = h.as_inner();    // `&CounterWitness`
let owned = h.into_inner();   // `CounterWitness`
```

Because `Data<..., I>` is `#[repr(transparent)]` over `pub I`, a pure type-level
witness keeps `core::mem::size_of::<Dom::Data<...>>() == 0`.

---

## 4. Abstract Instantiation Inside `du_t3::program!` (Struct Literals)

Inside a `zfn` body or `match` arm, you construct a `zstruct` term directly
using **struct literal syntax**:

```text
Dom::AsTrait<TArgs...> {
    type Field = <type_expr>;
    const NAME: <ty> = <const_expr>;
    fn name(<params>) -> <ret> { <body> }
}
```

### Example 1: Parameterized literal (`Swap`)

```rust
du_t3::program! {
    zfn Swap<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
        Pair::AsTrait<T2, T1> {
            type Fst = Pair::Snd<T1, T2, P>;
            type Snd = Pair::Fst<T1, T2, P>;
        }
    }
}
```

**How it lowers (`_struct_0`):**
1. The macro scans the literal's `targs` and items and computes the **transitive
   capture closure** over the enclosing scope (`T1`, `T2`, `P` — capturing `T1`
   and `T2` because `P`'s bound `Pair::AsTrait<T1, T2>` depends on them).
2. It mints a hidden child module `_struct_0` with a carrier struct
   `Carrier<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>` implementing
   `Pair::Interface<T2, T1>`.
3. Any `Callee::Call<...>` / `Sig::Apply<...>` obligations inside field RHSs
   are placed on **both** `_struct_0`'s `impl Interface` `where`-clause and the
   enclosing `ImplCompute` impl's `where`-clause, along with
   `_struct_0::Carrier<T1, T2, P>: Pair::Interface<T2, T1>`.
4. The expression evaluates to `Pair::Data<T2, T1, _struct_0::Carrier<T1, T2, P>>`.

```rust
#[doc(hidden)]
pub mod _struct_0 {
    use super::__fn::*;
    use super::__scope;
    use super::__fn;

    pub struct Carrier<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>(
        ::core::marker::PhantomData<fn() -> (T1, T2, P)>,
    );

    impl<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>> Pair::Interface<T2, T1>
        for Carrier<T1, T2, P>
    {
        type Fst = Pair::Snd<T1, T2, P>;
        type Snd = Pair::Fst<T1, T2, P>;
    }
}

impl<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>> ImplCompute
    for InputArgs<T1, T2, P>
where
    _struct_0::Carrier<T1, T2, P>: Pair::Interface<T2, T1>,
{
    type _Ret = Pair::Data<T2, T1, _struct_0::Carrier<T1, T2, P>>;
}
```

### Example 2: `ToSchema` — returning a rich `zstruct` from a `zenum` match

```rust
du_t3::program! {
    zenum SchemaKind {
        Unique,
        Set,
        Meta,
    }

    zstruct Schema {
        type Kind: SchemaKind::AsTrait;
        type Storage: StorageBackend;
        const BATCH_SIZE: usize;
        fn describe() -> &'static str;
    }

    zfn ToSchema<K: SchemaKind::AsTrait>: Schema::AsTrait {
        use SchemaKind::*;
        match K as SchemaKind::AsTrait {
            Unique => Schema::AsTrait {
                type Kind = Unique;
                type Storage = UniqueStorage;
                const BATCH_SIZE: usize = 1;
                fn describe() -> &'static str { "SchemaKind::Unique" }
            },
            Set => Schema::AsTrait {
                type Kind = Set;
                type Storage = SetStorage;
                const BATCH_SIZE: usize = 64;
                fn describe() -> &'static str { "SchemaKind::Set" }
            },
            Meta => Schema::AsTrait {
                type Kind = Meta;
                type Storage = MetaStorage;
                const BATCH_SIZE: usize = 16;
                fn describe() -> &'static str { "SchemaKind::Meta" }
            },
        }
    }
}
```

Each match arm mints its own `_struct_0`, `_struct_1`, `_struct_2` carrier
module (`pub struct Carrier;` when no enclosing variables are captured) and
returns `Schema::Data<_struct_k::Carrier>`.

### Inline literals in expression positions

Struct literals also compose inside expressions — in constructor arguments,
call arguments, `let` right-hand sides, fields of other literals, and `match`
scrutinees — without needing a dedicated body position:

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

    /// A `let`-bound literal, projected by the tail `match`.
    zfn LetLit<M: Mode::AsTrait>: Mode::AsTrait {
        {
            let C: Config::AsTrait = Config::AsTrait {
                type Tag = M;
                const MAX_RETRIES: usize = 1;
                fn label() -> &'static str { "let" }
            };
            match Config::Tag<C> as Mode::AsTrait {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }
}
```

Each inline literal is rewritten to `Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`
with exactly the same `_struct_k` lowering as a whole-body literal (see
Example 1), minted as a sibling module under the enclosing `zfn`.

---

## 5. `where` Clauses

An optional `where` clause after the parameters is a well-formedness
precondition on the domain's parameters:

```rust
du_t3::program! {
    /// Exists only for `Mode::Safe`.
    zstruct Refinement<M: Mode::AsTrait> where M: AssertEq<Mode::Safe> {
        type Note: Nat::AsTrait;
    }

    zfn MakeRefinement<U: Unit::AsTrait>: Refinement::AsTrait<Mode::Safe> {
        Refinement::AsTrait<Mode::Safe> {
            type Note = Nat::Zero;
        }
    }
}
```

The predicates ride every parameterized item of the domain — `AsType`,
`Interface`, `Data`, `Motive`, `Matcher`, `HasElim`, `AsTrait`, the impls, and
the projection aliases — so the domain can only be formed, implemented, or
eliminated for parameters satisfying them. As for Rust traits, where clauses
are not implied at use sites: a generic function over
`H: Refinement::AsTrait<M>` must also know `M: AssertEq<Mode::Safe>` to name
the domain's items. A bare kernel judgement `AssertEq<L, R>` is accepted as
sugar for `L: AssertEq<R>` (a trailing comma is tolerated: `where AssertEq<L, R,>`),
and the callee obligations of any `zfn` call named in a predicate ride along
with it, exactly as on `decl zfn` and `zfn`:

```rust
du_t3::program! {
    /// Exists only where `N` is a fixed point of `Double`.
    zstruct Doubled<N: Nat::AsTrait> where AssertEq<N, Double::Call<Nat::Zero>,> {
        type Note: Nat::AsTrait;
    }
}
```

Other predicates need a subject (`T: Clone`).

---

## 6. Using Projections

### 6.1 Inside `zfn`

Because `Dom::AsTrait` re-declares every `type`, `const`, and `fn` item of
`Dom::Interface` and `Data<..., I>` forwards them directly onto `AsTrait`,
you **never** need to unpack `Data<..., I>` with a `match` to project fields
of a `zstruct`. There are two equivalent ways to project directly from
`P: Dom::AsTrait<...>`:

1. **Top-level projection aliases** (concise shorthand):
   ```rust
   zfn Swap<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
       Pair::AsTrait<T2, T1> {
           type Fst = Pair::Snd<T1, T2, P>;
           type Snd = Pair::Fst<T1, T2, P>;
       }
   }

   /// Also usable directly as a `match` expression scrutinee:
   zfn InvertConfigMode<C: Config::AsTrait>: Mode::AsTrait {
       use Mode::*;
       match Config::Tag<C> as Mode::AsTrait {
           Fast => Safe,
           Safe => Fast,
       }
   }
   ```

2. **Direct associated-item projection on `Dom::AsTrait`** (the explicit form
   that the top-level alias expands to — and the same syntax used for `const`
   and `fn` items):
   ```rust
   zfn Swap<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
       Pair::AsTrait<T2, T1> {
           type Fst = <P as Pair::AsTrait<T1, T2>>::Snd;
           type Snd = <P as Pair::AsTrait<T1, T2>>::Fst;
       }
   }
   ```

> **Note on polymorphic projections as scrutinees:** `Pair::Fst<Mode::AsType, Nat::AsType, P>`
> (i.e., `<P as Pair::AsTrait<Mode::AsType, Nat::AsType>>::Fst`) has bound
> `TypeCheck<Mode::AsType>`, not `Mode::AsTrait` (because `Pair` is polymorphic
> in `T1: Type`). A monomorphic field like `Config::Tag<C>` has bound
> `Mode::AsTrait` directly and can be matched on immediately.

> **Note on `Dom::Data`:** Because `zstruct` implements the uniform domain
> contract (`Matcher::Data<I: Interface<...>>`), pattern-matching on
> `Dom::Data<..., I: Dom::Interface<...>>` is also supported if you
> specifically need the underlying `I: Interface` witness, though projection
> never requires it.

### 6.2 In Userspace Rust Code

From ordinary Rust code, a `zstruct` term `Cfg` (whether manually constructed
via `Data<Witness>` or computed via `MakeConfig::Call<Mode::Safe>`) exposes:

- **Type-level projections**:
  ```rust
  type Cfg = MakeConfig::Call<Mode::Safe>;
  type Tag = Config::Tag<Cfg>;                  // normalizes to `Mode::Safe`
  assert_defeq::<Config::Tag<Cfg>, Mode::Safe>();
  ```
- **Runtime `const` and `fn` items** via `<Term as Dom::AsTrait>::...`:
  ```rust
  assert_eq!(<Cfg as Config::AsTrait>::MAX_RETRIES, 3);
  assert_eq!(<Cfg as Config::AsTrait>::label(), "safe");
  ```
- **First-class nesting inside `zenum`s and other `zstruct`s**:
  ```rust
  type PairList = List::Cons<
      Pair::AsType<Nat::AsType, Nat::AsType>,
      NatPair,
      List::Nil<Pair::AsType<Nat::AsType, Nat::AsType>>,
  >;
  ```

---

## 7. Attaching Items to a `zstruct`: `impl Dom { ... }`

A `zstruct` takes attached items exactly like a `zenum` (`docs/zenum.md` §6):
every `impl Dom { ... }` block declared in the same `du_t3::program!` block
merges into `pub mod Dom`, in declaration order, after the uniform ABI and the
projections. The `impl` parameters and domain arguments instantiate the
receiver of associated `zfn`s:

```rust
du_t3::program! {
    zstruct Pair<T1: Type, T2: Type> {
        type Fst: TypeCheck<T1>;
        type Snd: TypeCheck<T2>;
    }

    impl<T1: Type, T2: Type> Pair<T1, T2> {
        /// Swap the components of the receiver.
        zfn Swap<Self>: Pair::AsTrait<T2, T1> {
            Pair::AsTrait<T2, T1> {
                type Fst = Self::Snd;
                type Snd = Self::Fst;
            }
        }

        /// Swap the receiver by matching on its data carrier.
        zfn SwapMatch<Self>: Pair::AsTrait<T2, T1> {
            match Self as Pair::AsTrait<T1, T2> {
                Pair::Data<T1, T2, I: Pair::Interface<T1, T2>> => Pair::AsTrait<T2, T1> {
                    type Fst = <I as Pair::Interface<T1, T2>>::Snd;
                    type Snd = <I as Pair::Interface<T1, T2>>::Fst;
                },
            }
        }

        /// A runtime name for the zero-sized data carrier (ordinary Rust: the
        /// item declares its own generics, not the `impl` block's).
        pub trait CarrierName {
            const NAME: &'static str;
        }
        impl<T1: Type, T2: Type, I: Pair::Interface<T1, T2>> CarrierName for Data<T1, T2, I> {
            const NAME: &'static str = "Pair";
        }
    }
}

fn assert_defeq<L: AssertEq<R>, R>() {}
type Swapped = Pair::Swap::Call<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
assert_defeq::<Pair::Fst<List::AsType<Nat::AsType>, Nat::AsType, Swapped>, List012>();
```

- `Self` in an associated `zfn` is the receiver: an ordinary parameter
  `__Self: Pair::AsTrait<T1, T2>` once lowered. Its items project as in
  userspace: `Self::Fst` and `Self::Snd` (§6.1), and `match Self` uses the
  single `Pair::Data<..., I: Pair::Interface<...>>` arm.
- Struct literals and matches on the receiver lower to the same `_struct_k`
  carriers and `_match_k` modules as in any `zfn`, so
  `du-t3-driver` verifies them identically (`docs/driver.md` §2.2).
- Pass-through Rust items are emitted verbatim inside `Pair`: a nested
  `impl SomeTrait for Data<...>` is a plain trait impl, not another DTT
  `impl` block.
