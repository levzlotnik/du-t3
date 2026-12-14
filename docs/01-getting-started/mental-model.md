# Mental Model: Traits as Dependent Types

You do **not** need to memorize type-theory formalism or `du-t3`'s emitted Rust ABI to write clean, idiomatic code. Five concrete distinctions explain almost everything you will encounter in daily authoring.

---

## 1. `Dom::AsType` vs. `Dom::AsTrait`

In Rust, **types** sit in generic argument slots (`TVec<T>`), while **traits** sit in bounds (`N: Trait`). Because `du-t3` embeds dependent types straight into Rust's trait system, every domain (`zenum`, `zstruct`, or `decl zfn`) exports **both**:

| Path | Kind in Rust | Where You Write It | Example |
|---|---|---|---|
| **`Dom::AsType<...>`** | Zero-sized `struct` (`impl Type`) | As a **type argument** passed to a `: Type` parameter | `TVec::AsTrait<TNat::AsType>`, `TypeCheck<ColSpec::AsType>` |
| **`Dom::AsTrait<...>`** | Sealed `trait` | As a **bound** constraining a term of `Dom` | `N: TNat::AsTrait`, `V: TVec::AsTrait<T, N = K>` |

### Side-by-Side Example

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// `TNat::AsType` is passed as the element TYPE to `TVec::AsTrait<...>`.
    /// `TVec::AsTrait<...>` and `TNat::AsTrait` are TRAIT BOUNDS on `V` and the return value.
    zfn SumVec<V: TVec::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<TNat::AsType, N: TNat::AsTrait = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::AsTrait, Tail: TVec::AsTrait<TNat::AsType>> =>
                TNat::Add::Call<Head, SumVec::Call<Tail>>,
        }
    }
}
```

Swapping them is one of the most common first-day mistakes:

```rust,does_not_compile
// WRONG: `TNat::AsTrait` is a trait, not a type argument!
zfn Broken<V: TVec::AsTrait<TNat::AsTrait>>: TNat::AsType { /* ... */ }
//                                           ^^^^^^^^^^^^
// WRONG: `TNat::AsType` is a struct, not a return trait bound!
```

> **Rule of thumb:** Passing a domain to `<T: Type>`? Write **`AsType`**. Constraining a term after `:`? Write **`AsTrait`**.

---

## 2. `TypeCheck<T>` vs. `Dom::AsTrait`

Why do polymorphic containers like `TList<T: Type>`, `TVec<T: Type>`, and `TOption<T: Type>` write `Head: TypeCheck<T>` instead of `Head: T`?

Because in Rust you cannot write `Head: T` when `T` is a generic type parameter (`T` is a type, not a trait). `du-t3` bridges that gap with **`TypeCheck<T>`**:

- **Upcasting is automatic (`Dom::AsTrait` ⇒ `TypeCheck<Dom::AsType>`)**: Every domain's `AsTrait` has `TypeCheck<AsType>` as a supertrait (the *`AsTrait` supertrait axiom*), so any `N: TNat::AsTrait` can be placed straight into `TVec::VCons<TNat::AsType, N, Tail>`.
- **Eliminating requires `Dom::AsTrait`**: `TypeCheck<T>` is an *open* conversion judgement — you can store and pass a `TypeCheck<T>` value polymorphically, but to `match` on it or project a GADT index (`V::N`), you need the concrete sealed `Dom::AsTrait<...>`.

### Concrete Example: Polymorphic `TVec::Head` vs. Specialized `SizeHead`

`du_t3::std::TVec::Head` works for *any* `T: Type`, so its return bound is `TypeCheck<T>`. Inside `examples/tensor/src/layout.rs`, we need the leading axis extent as a full `Size::AsTrait` (so we can pass it to `Size::Pred::Call<...>` and `Size::Mul::Call<...>`). Writing a 6-line domain-specialized helper narrows the `VCons` arm field directly to `Head: Size::AsTrait`:

```rust,compiles
du_t3::program! {
    /// Polymorphic `TVec::Head` returns `TypeCheck<Size::AsType>`.
    /// `SizeHead` narrows the `VCons` arm to return a full `Size::AsTrait`!
    zfn SizeHead<
        K: TNat::AsTrait,
        V: TVec::AsTrait<Size::AsType, N = TNat::Succ<K>>,
    >: Size::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<Size::AsType> => !,
            VCons<Size::AsType, Head: Size::AsTrait, Tail: TVec::AsTrait<Size::AsType>> => Head,
        }
    }
}
```

The same rule applies to `TBool::If`: if your function returns `TNat::AsTrait` (not `TypeCheck<T>`), `match B` directly instead of routing through `TBool::If::Call<...>`.

---

## 3. `Fn::Call<...>` vs. `Fn::App<...>` vs. `Fn::CanCall<...>` vs. `Fn::AsTerm`

Every `zfn Name<Args...>: RetBound` exports four distinct handles. Here is how all four show up in real code:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat};

du_t3::program! {
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<N, N>
    }

    impl<X: TypeCheck<TNat::AsType>> Double<X>
        as TFn<A = TNat::AsType, B = TNat::AsType>(X)
    where
        X: TNat::AsTrait;
}

/// 1. `Call<...>` — evaluated normal form in expressions and type aliases:
type Six = Double::Call<TNat::lit!(3)>;

/// 2. `App<...>` — unevaluated carrier for `IsDefEq` bounds in `where` clauses:
pub fn require_same_double<A: TNat::AsTrait, B: TNat::AsTrait>()
where
    Double::App<A>: IsDefEq<Double::App<B>>,
{}

/// 3. `CanCall<...>` — callability precondition when calling `Call` generically from plain Rust:
pub fn double_runtime<N: TNat::AsTrait>() -> usize
where
    (): Double::CanCall<N>,
    Double::Call<N>: TNat::Reify,
{
    TNat::to_usize::<Double::Call<N>>()
}

/// 4. `AsTerm` — zero-generic handle passed to higher-order `decl zfn` lambdas:
type Mapped = TList::Map::Call<
    TNat::AsType,
    TNat::AsType,
    TFn::Lambda<TNat::AsType, TNat::AsType, Double::AsTerm>,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
>;
```

| Handle | Role | Rule of Thumb |
|---|---|---|
| **`Name::Call<...>`** | Evaluated output (`<App as Eval>::__DttEvalOut`) | Use everywhere you want the computed result |
| **`Name::App<...>`** | Unevaluated expression (`impl Expr + Eval`) | Use inside `L: IsDefEq<R>` bounds over generic arguments |
| **`Name::CanCall<...>`** | Call-site precondition (`(): Name::CanCall<...>`) | Add to plain Rust generic `fn`/`impl` blocks calling `Name::Call` |
| **`Name::AsTerm`** | First-class handle for `Name` itself | Pass into `Sig::Lambda<..., Name::AsTerm>` |

---

## 4. `zenum` vs. `zstruct` (And Why to Prefer `zstruct` Over Plain Rust `trait`s)

When modeling a new abstraction in a `du-t3` crate:

- Choose **`zenum`** for **closed inductive sums and indexed GADTs** — finite sets of constructors you pattern-match on (`Size`, `DimIdx`, `Coord`, `ColKind`, `Row`, `Columns`). Constructors can be pure ZSTs (compile-time indices) **or stateful** (`{ field: Ty, ... }`, emitting a clean `pub fn new(...) -> Self`).
- Choose **`zstruct`** for **dependent records, runtime interfaces, lenses, and reification carriers** (`TensorLayout`, `BufferStorage`, `ColRepr`, `ColSpec`, `ColumnView`, `SchemaOps`, `ColLens`). Every `zstruct` automatically gives you:
  1. `Dom::Interface` (implementable on any concrete Rust struct `I`),
  2. `Dom::Data<..., I>` (transparent wrapper with `new`, `into_inner`, `Deref`, `DerefMut`),
  3. `Dom::AsTrait` (sealed DTT judgement usable inside `zfn`s and `TVec`s),
  4. `Dom::AsDynTrait` (automatic object-safe trait for `&dyn Dom::AsDynTrait` heterogeneous dispatch), and
  5. top-level projection aliases (`Dom::Field<C>`).

Because `zstruct` integrates directly with `zfn`, inline literals (`Dom::AsTrait { ... }`), `TVec`, and `dyn` dispatch, idiomatic `du-t3` crates rarely write plain Rust `trait`s — both flagship crates (`examples/tensor` and `examples/registry`) contain **zero plain Rust traits**.

---

## 5. Zero Runtime Baggage ("Duty-Free")

Every pure type-level `zenum` constructor, `AsType`, `App`, `IsDefEq` bound, and ZST `zstruct` witness is a **zero-sized type (ZST)** erased completely by LLVM:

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

And in `examples/registry`, borrowing column 1 (`table.column::<TFin::lit!(1 below 4)>()`) compiles straight to `&self.cols.rest.col.as_inner().as_slice()` — returning `&[Option<f32>]` with zero loop, zero runtime tag check, and zero `Option` unwrap.
