# The DTT Kernel & Uniform Rust ABI

This document describes the pure-Rust foundation underneath `dtt!`: the minimal
kernel crate (`crates/dtt`), the uniform `{formation, intro, elim, conv}` domain
contract shared by every type former, how `zenum`, `zstruct`, and `decl zfn`
specialize that contract, and the module layout of `zfn` functions.

Everything here is plain stable Rust 2024. **Rustc's trait solver is the entire
type checker and reduction engine** — there is no external interpreter or
separate type-checking kernel.

---

## 1. Foundational Choices

1. **Universe-free, definitional equality only.**
   Rust trait bounds express *definitional* equality (`T: AssertEq<U>` via a
   single reflexive impl), not propositional equality. There is no `Prop`, no
   `Eq` domain, no `Univ` hierarchy, and no `theorem`/`proof` syntax. Every type
   former inhabits the single open sort `Type`.
2. **One uniform domain contract.**
   Every domain — the kernel's `Unit`, every `zenum`, every `zstruct`, and every
   `decl zfn` — lowers into the exact same four-position module layout
   (`formation`, `intro`, `elim`, `conv`) plus a root `AsTrait`.
3. **The `AsTrait` supertrait axiom.**
   `{Dom}::AsTrait<TArgs...>` **always** carries `TypeCheck<{Dom}::AsType<TArgs...>>`
   as a supertrait alongside `Gate` and `HasElim<TArgs...>`. Any term bound by
   `Dom::AsTrait<...>` therefore automatically satisfies `TypeCheck<Dom::AsType<...>>`
   and `InferType<Type = Dom::AsType<...>>`.
4. **Generic `Type` parameters on telescopes.**
   All `: Type` parameters appear as generic trait parameters on `AsType`,
   `AsTrait`, `Motive`, `Matcher`, `HasElim`, `Domain`, `Eval`, `Capture`, and
   `ComputeBlock` — never as associated types on `Domain`. This keeps recursive
   polymorphic functions checking at fixed element types and prevents solver
   overflow (`E0275`).

---

## 2. The Minimal Kernel (`crates/dtt`)

`crates/dtt` has zero dependencies and is never macro-emitted. It defines four
judgement traits, one canonical `Unit` domain, and a `prelude` module:

```rust
#![allow(non_snake_case)]

/// The sort of types. Open: any crate may form new types.
pub trait Type {}

/// The inference judgement: every term carries its type.
pub trait InferType {
    type Type: Type;
}

/// The checking judgement: `Self` checks against `T`.
pub trait TypeCheck<T: Type>: InferType<Type = T> {}

/// Every inferrable term checks against its inferred type.
impl<Term: InferType> TypeCheck<Term::Type> for Term {}

/// Definitional equality: holds iff both sides normalize to the same type.
pub trait AssertEq<Rhs> {}

/// The sole witness: reflexivity.
impl<T> AssertEq<T> for T {}
```

### The kernel `Unit` domain

Rather than special-casing a bare `struct Unit;` and `struct Tt;`, `crates/dtt`
hosts `pub mod Unit` using the exact expanded `zenum Unit { Tt }` ABI:

- `Unit::formation::{seal::Sealed, Gate, AsType}` (`impl Type for AsType {}`)
- `Unit::intro::Tt` (`Sealed`, `Gate`, `InferType<Type = AsType>`)
- `Unit::elim::{Motive, Matcher, HasElim}`
- `Unit::AsTrait: Gate + TypeCheck<AsType> + HasElim` + blanket impl
- `Unit::conv` (`impl HasElim for Tt { type Elim<M: Matcher> = M::Tt; }`)

Match-exhaustiveness witnesses inside every user `zfn` therefore spell
`Unit::AsType` and `Unit::Tt` through the exact same domain contract as any
user-defined `zenum`.

### The kernel `prelude`

```rust
pub mod prelude {
    pub use crate::{AssertEq, InferType, Type, TypeCheck, Unit};
}
```

Every emitted module begins with `use super::*;`, so importing
`use dtt::prelude::*;` at the enclosing module scope makes the five kernel names
visible throughout every emitted submodule without hardcoding crate paths.

---

## 3. The Uniform Domain Module Structure

Every domain `Dom<T_1: Type, ..., T_k: Type>` lowers into a module with the
following shape in pure Rust:

```rust
pub mod Dom {
    use super::*;

    /// 1. Formation: seal, gate, and the type former `AsType`.
    pub mod formation {
        use super::*;

        /// Private seal module: downstream crates cannot name `seal` (E0603)
        /// or implement `Gate` for foreign types (E0277).
        pub(super) mod seal {
            pub trait Sealed {}
        }

        /// Public to name in bounds, sealed to implement.
        pub trait Gate: seal::Sealed {}

        /// Type-level representation of `Dom` as a `Type`.
        pub struct AsType<T1: Type, /* ... */>(
            ::core::marker::PhantomData<fn() -> (T1, /* ... */)>,
        );

        impl<T1: Type, /* ... */> Type for AsType<T1, /* ... */> {}
    }

    pub use formation::{AsType, Gate};

    /// 2. Introduction: canonical inhabitants implementing `seal::Sealed`,
    ///    `Gate`, and `InferType<Type = AsType<...>>`.
    pub mod intro {
        use super::formation::seal;
        use super::*;
        /* Domain-kind-specific introductions (see Section 4). */
    }

    /* Re-exports of canonical introductions at `Dom::*`. */

    /// 3. Elimination: compressed 2-trait eliminator (`Motive`, `Matcher`, `HasElim`).
    pub mod elim {
        use super::*;

        pub trait Motive<T1: Type, /* ... */> {
            type At<P: HasElim<T1, /* ... */>>: Type;
        }

        pub trait Matcher<T1: Type, /* ... */> {
            type Motive: Motive<T1, /* ... */>;
            /* One inlined GAT arm per canonical introduction. */
        }

        pub trait HasElim<T1: Type, /* ... */>: Sized {
            type Elim<M: Matcher<T1, /* ... */>>: TypeCheck<
                <M::Motive as Motive<T1, /* ... */>>::At<Self>,
            >;
        }
    }

    pub use elim::{HasElim, Matcher, Motive};

    /// Point judgement: always combines `Gate`, `TypeCheck<AsType<...>>`,
    /// and `HasElim<...>`.
    pub trait AsTrait<T1: Type, /* ... */>:
        Gate + TypeCheck<AsType<T1, /* ... */>> + HasElim<T1, /* ... */>
    {
        /* Empty for `zenum` / `decl zfn`; record items for `zstruct`. */
    }

    /* Point-judgement impl (blanket for `zenum`; carrier impl for `zstruct`/`decl zfn`). */

    /// 4. Conversion: `HasElim` reduction rules on each canonical introduction.
    pub mod conv {
        use super::*;
        /* One `impl HasElim` per canonical introduction. */
    }
}
```

### Why `PhantomData<fn() -> ...>`?

Every parameterized marker struct uses `PhantomData<fn() -> Tuple>` rather than
`PhantomData<Tuple>` so type parameters stay **invariant** (never silently
covariant/contravariant) and do not impose drop-check or auto-trait leakage.

### Why `pub(super) mod seal`?

`seal` is visible to sibling submodule `intro` inside `pub mod Dom`, and
inaccessible to everything outside `pub mod Dom`:
- Naming `Dom::formation::seal::Sealed` from outside `Dom` fails with **`E0603`**.
- Writing `impl Dom::Gate for Foreign {}` fails with **`E0277`** (and rustc's
  sealed-trait help lists only the canonical introductions of `Dom`).

---

## 4. Specializations: `zenum`, `zstruct`, and `decl zfn`

All three domain kinds share `formation` and `elim`'s `Motive`/`HasElim`
skeleton verbatim; they differ only in their canonical introductions (`intro`),
`Matcher` arm shape, `AsTrait` body/impl, and any extra module-root helpers:

| Aspect | `zenum` | `zstruct` | `decl zfn` |
|---|---|---|---|
| `intro` items | One `pub struct Ctor<...>` per constructor | `pub trait Interface<TArgs...>` + `pub struct Data<TArgs..., I: Interface<TArgs...>>` | `pub trait Interface<TArgs...>` + `pub struct Lambda<TArgs..., I: Interface<TArgs...>>` |
| `Matcher` arms | One GAT per constructor (fields first, then `IH_{field}` for recursive fields) | Single GAT `type Data<I: Interface<TArgs...>>` | Single GAT `type Lambda<I: Interface<TArgs...>>` |
| `AsTrait` body | Empty | Re-declares every `type`, `const`, and `fn` item of the record | Empty |
| `AsTrait` impl | Blanket `impl<..., Term: Gate + TypeCheck<AsType<...>> + HasElim<...>> AsTrait<...> for Term` | Carrier impl on `Data<TArgs..., I>` forwarding all items to `I::` | Carrier impl on `Lambda<TArgs..., I>` |
| `conv` impl | One `impl HasElim` per constructor calling `M::Ctor<fields..., IHs...>` | `impl HasElim` for `Data<..., I>` calling `M::Data<I>` | `impl HasElim` for `Lambda<..., I>` calling `M::Lambda<I>` |
| Extra module-root ABI | None | Top-level type-field projection aliases `pub type Field<TArgs..., D: AsTrait<TArgs...>>` | Application ABI: `Domain<TArgs...>`, `Ind<AllArgs...>`, `Eval<TArgs..., Input>`, `Lambda` forwarding blanket, `Apply<TArgs..., F, TermArgs...>` |

### `zstruct` in pure Rust (summary)

```rust
pub mod Pair {
    use super::*;
    pub mod formation { /* seal, Gate, AsType<T1, T2>, impl Type */ }
    pub use formation::{AsType, Gate};

    pub mod intro {
        use super::formation::seal;
        use super::*;

        pub trait Interface<T1: Type, T2: Type> {
            type Fst: TypeCheck<T1>;
            type Snd: TypeCheck<T2>;
        }

        pub struct Data<T1: Type, T2: Type, I: Interface<T1, T2>>(
            ::core::marker::PhantomData<fn() -> (T1, T2, I)>,
        );
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> seal::Sealed for Data<T1, T2, I> {}
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> Gate for Data<T1, T2, I> {}
        impl<T1: Type, T2: Type, I: Interface<T1, T2>> InferType for Data<T1, T2, I> {
            type Type = AsType<T1, T2>;
        }
    }
    pub use intro::{Data, Interface};

    pub mod elim { /* Motive<T1, T2>, Matcher<T1, T2> with `type Data<I>`, HasElim<T1, T2> */ }
    pub use elim::{HasElim, Matcher, Motive};

    pub trait AsTrait<T1: Type, T2: Type>:
        Gate + TypeCheck<AsType<T1, T2>> + HasElim<T1, T2>
    {
        type Fst: TypeCheck<T1>;
        type Snd: TypeCheck<T2>;
    }

    impl<T1: Type, T2: Type, I: Interface<T1, T2>> AsTrait<T1, T2> for Data<T1, T2, I> {
        type Fst = I::Fst;
        type Snd = I::Snd;
    }

    pub mod conv { /* impl HasElim for Data => M::Data<I> */ }

    pub type Fst<T1: Type, T2: Type, D: AsTrait<T1, T2>> = <D as AsTrait<T1, T2>>::Fst;
    pub type Snd<T1: Type, T2: Type, D: AsTrait<T1, T2>> = <D as AsTrait<T1, T2>>::Snd;
}
```

### `decl zfn` in pure Rust (summary)

A `decl zfn` is both a first-class sealed domain (`Lambda<TArgs..., I>` can be
stored in `Pair`, `List`, etc.) and an orphan-safe application interface:

```rust
pub mod ListBinOp {
    use super::*;
    /* Standard formation, intro::{Interface<T>, Lambda<T, I>}, elim, AsTrait<T>, conv */

    pub trait Domain<T: Type> {
        type L1: List::AsTrait<T>;
        type L2: List::AsTrait<T>;
    }

    pub struct Ind<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>(
        ::core::marker::PhantomData<fn() -> (T, L1, L2)>,
    );

    impl<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>> Domain<T> for Ind<T, L1, L2> {
        type L1 = L1;
        type L2 = L2;
    }

    /// Implemented by each `zfn as ListBinOp` on its local `Body` type
    /// (RFC 2451 orphan-safe in any downstream crate).
    pub trait Eval<T: Type, Input: Domain<T>> {
        type Out: List::AsTrait<T>;
    }

    /// Forwarding blanket: applying a `Lambda<T, I>` delegates to `I: Eval`.
    impl<T: Type, I: Interface<T>, Input: Domain<T>> Eval<T, Input> for Lambda<T, I>
    where
        I: Eval<T, Input>,
    {
        type Out = <I as Eval<T, Input>>::Out;
    }

    /// Higher-order application alias.
    pub type Apply<
        T: Type,
        F: AsTrait<T>,
        L1: List::AsTrait<T>,
        L2: List::AsTrait<T>,
    > = <F as Eval<T, Ind<T, L1, L2>>>::Out;
}
```

---

## 5. The `zfn` Module Structure in Pure Rust

### 5.1 Standalone `zfn`

A standalone `zfn` owns its own input telescope `Domain<TArgs...>`, evaluation
judgement `Eval<TArgs...>`, canonical input record `Ind<AllArgs...>`, and
calling alias `Call<AllArgs...>`:

```rust
pub mod Add {
    use super::*;
    use Nat::*;

    pub trait Domain {
        type A: Nat::AsTrait;
        type B: Nat::AsTrait;
    }

    pub trait Eval: Domain {
        type Out: Nat::AsTrait;
    }

    pub struct Ind<A: Nat::AsTrait, B: Nat::AsTrait>(
        ::core::marker::PhantomData<fn() -> (A, B)>,
    );

    impl<A: Nat::AsTrait, B: Nat::AsTrait> Domain for Ind<A, B> {
        type A = A;
        type B = B;
    }

    pub type Call<A: Nat::AsTrait, B: Nat::AsTrait> = <Ind<A, B> as Eval>::Out;

    /* Private exhaustiveness witness `_match_0_check` (when body is a match). */

    /* One `impl Eval` clause per match arm (or one direct clause). */
    impl<B: Nat::AsTrait> Eval for Ind<Zero, B> {
        type Out = B;
    }
    impl<K: Nat::AsTrait, B: Nat::AsTrait> Eval for Ind<Succ<K>, B>
    where
        Add::Ind<K, B>: Add::Eval,
    {
        type Out = Succ<Add::Call<K, B>>;
    }
}
```

### 5.2 Signature-implementing `zfn as Sig`

A `zfn as Sig` creates a local marker struct `Body`, implements
`Sig::Interface<TArgs...>` and `Sig::Eval<TArgs..., Sig::Ind<...>>` for `Body`
(legal in **any** downstream crate by RFC 2451 because `Body` is local), exposes
`AsTerm<TArgs...> = Sig::Lambda<TArgs..., Body>`, and bridges direct calls onto
the exact same `Name::Ind<AllArgs...>: Name::Eval<TArgs...>` convention:

```rust
pub mod Concat {
    use super::*;
    use List::*;

    pub struct Body;
    impl<T: Type> ListBinOp::Interface<T> for Body {}

    pub type AsTerm<T: Type> = ListBinOp::Lambda<T, Body>;
    pub use ListBinOp::Ind;

    /// Local direct-call bridge: keeps `Call`'s WF obligation identical to
    /// standalone `zfn` (`Concat::Ind<T, L1, L2>: Concat::Eval<T>`).
    pub trait Eval<T: Type>: ListBinOp::Domain<T> {
        type Out: List::AsTrait<T>;
    }

    impl<T: Type, Input: ListBinOp::Domain<T>> Eval<T> for Input
    where
        Body: ListBinOp::Eval<T, Input>,
    {
        type Out = <Body as ListBinOp::Eval<T, Input>>::Out;
    }

    pub type Call<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>> =
        <ListBinOp::Ind<T, L1, L2> as Eval<T>>::Out;

    /* Private `_match_0_check` witness + `impl ListBinOp::Eval<T, ...> for Body` clauses. */
}
```

**Why `Call` routes through the local bridge `Eval` instead of `Sig::Apply`:**
If `Call` were defined directly as `Sig::Apply<T, AsTerm<T>, L1, L2>`, then a
recursive call's WF obligation would chain through `Lambda`'s blanket to
`Body: Sig::Eval<T, Sig::Ind<T, Tail, L2>>`, which does not match the uniform
call-site obligation `Callee::Ind<Args...>: Callee::Eval<TArgs...>`. Routing
`Call` through the local bridge aligns `Call`'s WF obligation verbatim with the
minted `where`-clause while remaining definitionally equal to
`Sig::Apply<T, AsTerm<T>, L1, L2>` at every concrete instantiation.

---

## 6. Fixed ABI Name Inventory

All fixed emitted names are pinned in `crates/dtt-macros/src/convention.rs`:

| Category | Names |
|---|---|
| Kernel (`dtt::prelude`) | `Type`, `InferType`, `TypeCheck`, `AssertEq`, `Unit`, `Unit::Tt` |
| Domain submodules | `formation`, `formation::seal`, `intro`, `elim`, `conv` |
| Domain traits / types | `Sealed`, `Gate`, `AsType`, `AsTrait`, `Motive`, `At`, `Matcher`, `HasElim`, `Elim`, `IH_` |
| Record / signature intro | `Interface`, `Data`, `Lambda` |
| Clause-function ABI | `Domain`, `Ind`, `Eval`, `Out`, `Call`, `Apply`, `Body`, `AsTerm` |
| Helper child modules | `_match_k`, `_match_k_check`, `_block_k` (`Capture`, `ComputeBlock`, `LocalCapture`, `__Return`), `_struct_k` (`Carrier`) |
