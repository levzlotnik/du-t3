# Mental Model: Traits as Dependent Types

You do **not** need to memorize type-theory formalism or `du-t3`'s emitted Rust ABI to write clean, idiomatic code. Five concrete distinctions explain almost everything you will encounter in daily authoring.

---

## 1. `Dom::AsType` vs. `Dom::Value`

In Rust, **types** sit in generic argument slots (`TVec<T>`), while **bounds** sit after `:`. Because `du-t3` embeds dependent types straight into Rust's trait system, every domain (`zenum`, `zstruct`, or `decl zfn`) exports **both**:

| Path | Kind in Rust | Where You Write It | Example |
|---|---|---|---|
| **`Dom::AsType<...>`** | Zero-sized `struct` (`impl Type`) | As a **type argument** passed to a `: Type` parameter | `TVec::Value<TNat::AsType>`, `OfType<ColSpec::AsType>` |
| **`Dom::Value<...>`** | Sealed `trait` | As a **bound** constraining a term of `Dom` | `N: TNat::Value`, `V: TVec::Value<T, N = K>` |

### Side-by-Side Example

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    use zfn TNat::Add;

    /// `TNat::AsType` is passed as the element TYPE to `TVec::Value<...>`.
    /// `TVec::Value<...>` and `TNat::Value` are VALUE BOUNDS on `V` and the return.
    zfn SumVec<V: TVec::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TNat::Add<Head, SumVec<Tail>>,
        }
    }
}
```

Swapping them is one of the most common first-day mistakes:

```rust,does_not_compile
// WRONG: `TNat::Value` is a trait, not a type argument!
zfn Broken<V: TVec::Value<TNat::Value>>: TNat::AsType { /* ... */ }
//                                           ^^^^^^^^^^^^
// WRONG: `TNat::AsType` is a struct, not a value bound!
```

> **Rule of thumb:** Passing a domain to `<T: Type>`? Write **`AsType`**. Constraining a term after `:`? Write **`Value`**.

---

## 2. `OfType<T>` vs. `Dom::Value`

Why do polymorphic containers like `TList<T: Type>`, `TVec<T: Type>`, and `TOption<T: Type>` write `Head: OfType<T>` instead of `Head: T`?

Because in Rust you cannot write `Head: T` when `T` is a generic type parameter (`T` is a type, not a trait). `du-t3` bridges that gap with **`OfType<T>`**:

- **`OfType<T>`** means "a normalizing term whose inferred type is definitionally equal to `T`" (`Normalizes<Type: IsDefEq<T>>`). It is the open, polymorphic inhabitant judgement.
- **`Dom::Value<...>`** is the sealed, evaluated point judgement of a concrete domain (`HasEval<__NF = Self>`, mono-safe): it carries the domain's elimination machinery (indices like `V::N`, motive/matcher elimination, canonical normal forms). To `match` on a value or project a GADT index (`V::N`), you need the concrete sealed `Dom::Value<...>`; to store or pass a term of an abstract type `T`, `OfType<T>` suffices.

### Concrete Example: Polymorphic `Head` vs. Specialized `NatHead`

`du_t3::std::TVec::Head` works for *any* `T: Type`, so its return bound is `OfType<T>`. Inside `examples/tensor/src/layout.rs`, we need the leading axis extent as a full `Size::Value` (so we can pass it to `Size::Pred<...>` and `Size::Mul<...>`). The same trick — narrowing an arm field from `OfType<T>` to the concrete domain judgement — works for `TNat`:

```rust,compiles
du_t3::program! {
    /// Polymorphic `Head` over any element type `T`: returns `OfType<T>`.
    zfn PolyHead<T: Type, K: TNat::Value, V: TVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
        }
    }

    /// Specialized `Head` over `TNat`: narrows the `VCons` arm field to a
    /// full `TNat::Value` judgement!
    zfn NatHead<K: TNat::Value, V: TVec::Value<TNat::AsType, N = TNat::Succ<K>>>: TNat::Value {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<TNat::AsType> => !,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> => Head,
        }
    }
}
```

The same rule applies to `TBool::If`: if your function returns `TNat::Value` (not `OfType<T>`), `match B` directly instead of routing through `TBool::If<...>`.

---

## 3. Calling a `zfn`: `Name<...>`, `Eval<...>`, `RetDom::Value`, and `__Lambda`

Every `zfn Name<Args...>: RetBound` shows up in user code in four ways:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat};

du_t3::program! {
    use decl zfn TFn;
    use zfn TNat::Add;

    zfn Double<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }

    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;
}

/// 1. `Double<...>` — the direct call: an unevaluated expression that
///    `HasEval` normalizes on demand in `type` aliases and `IsDefEq` bounds:
type Six = Double<TNat::lit!(3)>;

/// 2. `Double<N>: TNat::Expr` (in plain Rust outside `du_t3::program!`) or
///    `Double<N>: TNat::Value` (inside `du_t3::program!`, where `fn`/`impl`
///    rewriting lowers it automatically) — the calling bound when calling
///    `Double` generically; `Eval<Double<N>>` is the evaluated normal form:
pub fn double_runtime<N: TNat::Value>() -> usize
where
    Double<N>: TNat::Expr,
    Eval<Double<N>>: TNat::Reify,
{
    TNat::to_usize::<Double<N>>()
}

/// 3. `Double__Lambda` — zero-generic function handle passed to
///    higher-order `decl zfn` lambdas:
type Mapped = TList::Map<
    TNat::AsType,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
    TNat::AsType,
    TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>,
>;
```

| Handle | Role | Rule of Thumb |
|---|---|---|
| **`Name<...>`** | The clause-function application: unevaluated in `Expr` position, normalized by `HasEval` on demand | Use everywhere you want the computed result (`assert_defeq::<Name<...>, Expected>()`) |
| **`Eval<Name<...>>`** | The evaluated normal form (`<Name<...> as HasEval>::__NF`) | Use inside bounds over the *result* (`Eval<Name<N>>: TNat::Reify`) and in quoting type aliases at runtime struct boundaries (`type Buf<N, T> = Buffer<Eval<N>, T>;`) |
| **`Name<...>: RetDom::Value`** *(in `program!`)* / **`RetDom::Expr`** *(plain Rust)* | Calling bound for abstract arguments | Write `::Value` + `:=` on regular Rust `fn`/`impl` inside `du_t3::program!` (auto-lowered + `__CanCall` synthesized), or `::Expr` in plain Rust outside `program!` |
| **`Name__Lambda`** | First-class handle for `Name` itself | Pass into `Sig::Lambda<..., Name__Lambda>` |

Kind-tagged imports bring the handles into scope: `use zfn TNat::Add;` binds `Add`, `Add__CanCall`, `Add__LocalEval`, and `Add__Lambda` at once (see [Functions & Compute Blocks](../02-language/zfn.md)).

---

## 4. `zenum` vs. `zstruct` (And Why to Prefer `zstruct` Over Plain Rust `trait`s)

When modeling a new abstraction in a `du-t3` crate:

- Choose **`zenum`** for **closed inductive sums and indexed GADTs** — finite sets of constructors you pattern-match on (`Size`, `DimIdx`, `Coord`, `ColKind`, `Row`, `Columns`). Constructors can be pure ZSTs (compile-time indices) **or stateful** (`{ field: Ty, ... }`, emitting a clean `pub fn new(...) -> Self`).
- Choose **`zstruct`** for **dependent records, runtime interfaces, lenses, and reification carriers** (`TensorLayout`, `BufferStorage`, `ColRepr`, `ColSpec`, `ColumnView`, `SchemaOps`, `ColLens`). Every `zstruct` automatically gives you:
  1. `Dom::Interface` (implementable on any concrete Rust struct `I`),
  2. `Dom::Data<..., I>` (transparent wrapper with `new`, `into_inner`, `Deref`, `DerefMut`),
  3. `Dom::Value` (sealed DTT judgement usable inside `zfn`s and `TVec`s),
  4. `Dom::AsDynTrait` (automatic object-safe trait for `&dyn Dom::AsDynTrait` heterogeneous dispatch), and
  5. top-level projection aliases (`Dom::Field<C>`).

Because `zstruct` integrates directly with `zfn`, inline literals (`Dom::Value { ... }`), `TVec`, and `dyn` dispatch, idiomatic `du-t3` crates rarely write plain Rust `trait`s — both flagship crates (`examples/tensor` and `examples/registry`) contain **zero plain Rust traits**.

---

## 5. Zero Runtime Baggage ("Duty-Free")

Every pure type-level `zenum` constructor, `AsType`, clause-function application, `IsDefEq` bound, and ZST `zstruct` witness is a **zero-sized type (ZST)** erased completely by LLVM:

```rust,compiles
use core::mem::size_of;
use du_t3_example_tensor::{ContiguousTensor, Shape2, Size};

// A rank-2 strided tensor carrying full shape, stride, offset, and cosize invariants
// is literally the size of a single raw pointer (8 bytes on 64-bit targets)!
assert_eq!(
    size_of::<ContiguousTensor<Shape2<Size::lit!(2), Size::lit!(3)>>>(),
    size_of::<*mut f32>()
);
```

And in `examples/registry`, borrowing column 1 (`table.column::<TFin::lit!(1 below 4)>()`) compiles straight to `<Focus<S, Ix> as ColLens::Value<S>>::get(&self.cols).as_inner().as_slice()` — returning `&[Option<f32>]` with zero loop, zero runtime tag check, and zero `Option` unwrap.