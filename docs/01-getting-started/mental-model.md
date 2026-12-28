# Mental Model: Traits as Dependent Types

You do **not** need type-theory formalism or the macro's generated trait layout to write clean `du-t3` code. Five concrete distinctions explain almost everything you will run into day to day.

---

## 1. `Dom::AsType` vs. `Dom::Value`

In Rust, **types** go in generic argument slots (`TVec<T>`), while **bounds** go after `:`. Because `du-t3` encodes dependent types in Rust's trait system, every domain (`zenum`, `zstruct`, or `decl zfn`) exports **both**:

| Path | Kind in Rust | Where You Write It | Example |
|---|---|---|---|
| **`Dom::AsType<...>`** | Zero-sized `struct` (`impl Type`) | As a **type argument** passed to a `: Type` parameter | `TVec::Value<TNat::AsType>`, `OfType<ColSpec::AsType>` |
| **`Dom::Value<...>`** | Sealed `trait` | As a **bound** constraining a term of `Dom` | `N: TNat::Value`, `V: TVec::Value<T, N = K>` |

### Side-by-Side Example

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    extern TNat::Add is zfn;

    /// `TNat::AsType` is passed as the element TYPE to `TVec::Value<...>`.
    /// `TVec::Value<...>` and `TNat::Value` are VALUE BOUNDS on `V` and the return.
    zfn SumVec<V: TVec::Value<TNat::AsType>>: TNat::Value {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TNat::Add<Head, SumVec<Tail>>,
        }
    }
}

#[test]
fn sum_vec_evaluates_at_compile_time() {
    type Nums = TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3), TNat::lit!(5)];
    assert_defeq::<SumVec<Nums>, TNat::lit!(10)>();
    assert_eq!(TNat::to_usize::<SumVec<Nums>>(), 10);
}
```

Swapping them is the most common first-day mistake:

```rust,does_not_compile
// WRONG: `TNat::Value` is a trait, not a type argument.
zfn Broken<V: TVec::Value<TNat::Value>>: TNat::AsType { /* ... */ }
//                                           ^^^^^^^^^^^^
// WRONG: `TNat::AsType` is a struct, not a value bound.
```

> **Rule of thumb:** Passing a domain to `<T: Type>`? Write **`AsType`**. Constraining a term after `:`? Write **`Value`**.

---

## 2. `OfType<T>` vs. `Dom::Value`

Why do generic containers like `TList<T: Type>`, `TVec<T: Type>`, and `TOption<T: Type>` write `Head: OfType<T>` instead of `Head: T`?

In Rust, you cannot use a generic type parameter `T` as a trait bound (`Head: T`). `du-t3` bridges that with **`OfType<T>`**:

- **`OfType<T>`** means "a term whose type evaluates to `T`". Use it when a container or helper is generic over an unknown element type `T`.
- **`Dom::Value<...>`** is the sealed bound for a concrete domain. Because the compiler knows the exact domain, `Dom::Value<...>` lets you `match` on values, read associated-type indices like `V::N`, and guarantees a normal form (a fully evaluated constructor value with no unreduced function calls left).

### Concrete Example: Polymorphic `Head` vs. Specialized `NatHead`

`du_t3::std::TVec::Head` works for any `T: Type`, so it returns `OfType<T>`. When you know the element type is concrete (such as `TNat::Value` below), you can narrow the `VCons` arm field from `OfType<T>` directly to the concrete domain bound. That lets callers pass the result straight into domain functions like `TNat::Add`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    extern TNat::Add is zfn;

    /// Polymorphic `Head` over any element type `T`: returns `OfType<T>`.
    zfn PolyHead<T: Type, K: TNat::Value, V: TVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        use TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
        }
    }

    /// Specialized `Head` over `TNat`: narrows the `VCons` arm field to `TNat::Value`.
    zfn NatHead<K: TNat::Value, V: TVec::Value<TNat::AsType, N = TNat::Succ<K>>>: TNat::Value {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<TNat::AsType> => !,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> => Head,
        }
    }

    /// Because `NatHead` returns `TNat::Value`, it feeds straight into `TNat::Add`.
    zfn HeadPlusOne<K: TNat::Value, V: TVec::Value<TNat::AsType, N = TNat::Succ<K>>>: TNat::Value {
        TNat::Add<NatHead<K, V>, TNat::lit!(1)>
    }
}

#[test]
fn poly_head_vs_nat_head() {
    type Nums = TVec::lit![TNat::AsType; TNat::lit!(7), TNat::lit!(3)];
    assert_defeq::<PolyHead<TNat::AsType, TNat::lit!(1), Nums>, TNat::lit!(7)>();
    assert_eq!(TNat::to_usize::<HeadPlusOne<TNat::lit!(1), Nums>>(), 8);
}
```

The same idea applies to `TBool::If`: if your function returns `TNat::Value` (rather than `OfType<T>`), `match B` directly instead of routing through `TBool::If<...>`.

---

## 3. Calling a `zfn`: `Name<...>`, `Eval<...>`, `RetDom::Value`, and `__Lambda`

Every `zfn Name<Args...>: RetBound` shows up in user code in four ways:

<div class="dtt-flow" data-preset="interop" data-titles="program! definition|Userspace uses" data-cols="0.95|1.15" data-legend="1:zfn head|2:Return bound vs ::Expr + Reify|3:impl zfn TFn vs Lambda|4:extern TFn vs TList::Map">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat};

du_t3::program! {
    /*[4*/extern TFn is decl zfn;/*]*/
    use TNat::Add is zfn;

    zfn /*[1*/Double/*]*/<N: TNat::Value>: /*[2*/TNat::Value/*]*/ {
        Add<N, N>
    }

    /*[3*/impl zfn TFn {
        A = TNat::AsType,
        B = TNat::AsType,
    } for Double<X>;/*]*/
}
```

```rust,pane-rust
// 1. Direct call: reduced on demand by `HasEval`.
type Six = /*[1*/Double/*]*/<TNat::lit!(3)>;

// 2. Generic call in plain Rust: spell out `::Expr`
//    (inside `program!`, write `::Value`) and `Reify`.
pub fn double_runtime<N: TNat::Value>() -> usize
where
    /*[2*/Double<N>: TNat::Expr,
    Eval<Double<N>>: TNat::Reify,/*]*/
{
    TNat::to_usize::<Double<N>>()
}

// 3. First-class handle for higher-order `decl zfn`.
type Mapped = /*[4*/TList::Map/*]*/<
    TNat::AsType,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
    TNat::AsType,
    /*[3*/TFn::Lambda<TNat::AsType, TNat::AsType,
                Double__Lambda>/*]*/,
>;
```

</div>

| Handle | Role | When to Use It |
|---|---|---|
| **`Name<...>`** | A type-level function call, reduced on demand by `HasEval` | Anywhere you want the computed result (`assert_defeq::<Name<...>, Expected>()`) |
| **`Eval<Name<...>>`** | The evaluated normal form of `Name<...>` | In bounds on the *result* (`Eval<Name<N>>: TNat::Reify`) or at runtime struct boundaries (`type Buf<N, T> = Buffer<Eval<N>, T>;`) |
| **`Name<...>: RetDom::Value`** *(in `program!`)* / **`RetDom::Expr`** *(plain Rust)* | Calling bound for abstract arguments | Write `::Value` + `:=` on Rust `fn`/`impl` items inside `du_t3::program!` (lowered automatically), or `::Expr` in plain Rust outside `program!` |
| **`Name__Lambda`** | First-class handle for `Name` itself | Pass into `Sig::Lambda<..., Name__Lambda>` |

To call a `zfn` defined in another module or block, import it with `use TNat::Add is zfn;` (or register an already-in-scope qualified path with `extern TNat::Add is zfn;`) inside your `du_t3::program!` block. `use ... is zfn` brings `Add`, `Add__Lambda`, and its evaluation helpers into scope together (see [Functions & Compute Blocks](../02-language/zfn.md)).

---

## 4. `zenum` vs. `zstruct` (And Why to Prefer `zstruct` Over Plain Rust `trait`s)

When modeling a new abstraction in a `du-t3` crate:

- Use **`zenum`** for **closed inductive enums and indexed GADTs**: a fixed set of constructors you pattern-match on (such as natural numbers, length-indexed vectors, or protocol states). Constructors can be pure zero-sized markers or carry runtime fields (`{ field: Ty, ... }`, which also generates `pub fn new(...) -> Self`).
- Use **`zstruct`** for **dependent records, runtime interfaces, lenses, and reification helpers**. Each `zstruct` generates:
  1. `Dom::Interface` (implementable on any concrete Rust struct `I`),
  2. `Dom::Data<..., I>` (transparent wrapper with `new`, `into_inner`, `Deref`, `DerefMut`),
  3. `Dom::Value` (sealed bound usable inside `zfn`s and `TVec`s),
  4. `Dom::AsDynTrait` (object-safe trait for `&dyn Dom::AsDynTrait` heterogeneous dispatch), and
  5. top-level projection aliases (`Dom::Field<C>`).

Because `zstruct` composes directly with `zfn`, inline literals (`Dom::Value { ... }`), `TVec`, and `dyn` dispatch, idiomatic `du-t3` crates rarely need plain Rust `trait`s (neither `examples/tensor` nor `examples/registry` defines one).

---

## 5. Zero Runtime Overhead

Every pure type-level `zenum` constructor, `AsType`, `zfn` application, `IsDefEq` bound, and ZST `zstruct` witness is a **zero-sized type (ZST)** that LLVM erases completely. Returning to `ShapedBuf` from [Your First `du_t3::program!`](quickstart.md):

```rust,compiles
du_t3::setup!();
use core::marker::PhantomData;
use core::mem::size_of;
use du_t3::std::{TList, TNat};

pub struct ShapedBuf<S: TList::Value<TNat::AsType>> {
    data: Vec<f32>,
    _shape: PhantomData<S>,
}

#[test]
fn shape_adds_zero_bytes_at_runtime() {
    type S2x3 = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)];

    // The type-level shape list `S2x3` erases completely: `ShapedBuf<S2x3>`
    // has the exact same layout and size as a plain `Vec<f32>`.
    assert_eq!(size_of::<ShapedBuf<S2x3>>(), size_of::<Vec<f32>>());
}
```

The same holds for deeper invariants: a pointer-sized strided tensor in `examples/tensor` stays `size_of::<*mut f32>()` (8 bytes on 64-bit targets), and indexed column lookups in `examples/registry` resolve statically to a direct slice borrow with no runtime loop or tag check.
