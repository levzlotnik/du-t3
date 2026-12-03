# The DTT Kernel & Uniform Rust ABI

This document describes the pure-Rust foundation underneath `du_t3::program!`:
the minimal kernel crate (`crates/du-t3`), the uniform
`{formation, intro, elim, conv}` domain
contract shared by every type former, how `zenum`, `zstruct`, and `decl zfn`
specialize that contract, and the module layout of `zfn` functions.

Everything here is plain stable Rust 2024. **Rustc's trait solver is the entire
type checker and reduction engine** — there is no external interpreter or
separate type-checking kernel.

---

## 1. Foundational Choices

1. **Universe-free, definitional equality in the kernel.**
   Rust trait bounds express *definitional* equality (`T: AssertEq<U>` via a
   single reflexive impl). There is no `Prop`, no `Univ` hierarchy, and no
   `theorem`/`proof` tactic language — every type former inhabits the single
   open sort `Type`. (User code can still define indexed propositional equality
   `zenum Eq<T: Type>: <A: TypeCheck<T>, B: TypeCheck<T>> -> Type` as a regular
   ATB-indexed GADT!)
2. **One uniform domain contract.**
   Every domain — the kernel's `Unit` and `Void`, every `zenum`, every `zstruct`,
   and every `decl zfn` — lowers into the exact same four-position module layout
   (`formation`, `intro`, `elim`, `conv`) plus a root `AsTrait`.
3. **The `AsTrait` supertrait axiom.**
   `{Dom}::AsTrait<Params...>` **always** carries
   `TypeCheck<{Dom}::AsType<Params..., Self::Idx...>>` as a supertrait alongside
   `formation::Gate`, `HasElim<Params...>`, and `Dtt::IsDttTerm<Kind>`. Any term
   bound by `Dom::AsTrait<...>` therefore automatically satisfies
   `TypeCheck<Dom::AsType<...>>` and `InferType<Type = Dom::AsType<...>>`.
4. **All function arguments as generic parameters on `Eval`.**
   Every `zfn` and `decl zfn` uses the `Body: Eval<AllArgs...>` ABI: all input
   parameters live directly in `Eval<AllArgs...>`'s generic list rather than as
   associated types on a `Domain` trait. This eliminates unnormalized `Self::Arg`
   projections in dependent return bounds (preventing `E0275` solver overflow
   across recursive indexed functions like `VecAppend` and `VecZip`).
   The same rule governs compute blocks: every captured ambient variable is a
   generic parameter of `Capture<Caps...>` / `ComputeBlock<Caps...>` carrying
   its own surface bound (unbounded and Rust-trait-bounded parameters
   included); only the `let` bindings are associated types.

---

## 2. The Minimal Kernel (`crates/du-t3`)

`crates/du-t3` (lib `du_t3`) is the single user-facing crate and is never
macro-emitted. It defines four judgement traits, two canonical domains (`Unit`
and `Void`), the self-hosted `Dtt` meta-domain, and a `prelude` module, and it
re-exports the `program!` proc-macro from `du-t3-macros` (its only dependency)
so `du_t3::program!` is all users need:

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

### The kernel `Unit` and `Void` domains

Rather than special-casing bare marker structs, `crates/du-t3` hosts both
`pub mod Unit` (`zenum Unit { Tt }`) and `pub mod Void` (`zenum Void {}`) using
the exact expanded `zenum` ABI:

- **`Unit`**:
  - `Unit::formation::{seal::Sealed, Gate, AsType}` (`impl Type`, `Dtt::IsDtt<Zenum>`)
  - `Unit::intro::Tt` (`Sealed`, `Gate`, `Dtt::IsDttTerm<Zenum>`, `InferType<Type = AsType>`)
  - `Unit::elim::{Motive, Matcher, HasElim}`
  - `Unit::AsTrait: Gate + TypeCheck<AsType> + HasElim + Dtt::IsDttTerm<Zenum>` + blanket impl
  - `Unit::conv` (`impl HasElim for Tt { type Elim<M: Matcher> = M::Tt; }`)
- **`Void`**:
  - Empty `intro` and `conv`; zero-arm `Matcher` (`type Motive: Motive;`).
  - Ex falso quodlibet via `HasElim`:
    `pub type Absurd<T: Type, V: AsTrait> = <V as elim::HasElim>::Elim<AbsurdMatcher<T>>;`
    which satisfies `TypeCheck<T>` for any `T: Type` and any abstract `V: Void::AsTrait`.

### The kernel `prelude`

```rust
pub mod prelude {
    pub use crate::{AssertEq, Dtt, InferType, Type, TypeCheck, Unit, Void};
}
```

Every emitted module begins with `use super::*;`, so `du_t3::setup!();` at the
top of the enclosing module — which expands to `use ::du_t3::prelude::*;` —
makes all kernel names visible throughout every emitted submodule without
hardcoding crate paths:

```rust
du_t3::setup!();

du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }
}
```

`du_t3::...` paths (such as `du_t3::program!`) already resolve through the
extern prelude, so `setup!` never binds the name `du_t3` and never conflicts
with an explicit `use du_t3;`.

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
| Extra module-root ABI | None (ATB indices live on `HasElim`/`Motive` and `AsType`) | Top-level type-field projection aliases `pub type Field<Params..., D: AsTrait<Params...>>` | Application ABI: `Eval<AllArgs...>`, `Lambda` forwarding blanket, `Apply<TArgs..., F, TermArgs...>` |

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

    /// Implemented by each `zfn as ListBinOp` on its local `Body` type
    /// (RFC 2451 orphan-safe in any downstream crate).
    pub trait Eval<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>> {
        type Out: List::AsTrait<T>;
    }

    /// Forwarding blanket: applying a `Lambda<T, I>` delegates to `I: Eval`.
    impl<T: Type, I: Interface<T>, L1: List::AsTrait<T>, L2: List::AsTrait<T>>
        Eval<T, L1, L2> for Lambda<T, I>
    where
        I: Eval<T, L1, L2>,
    {
        type Out = <I as Eval<T, L1, L2>>::Out;
    }

    /// Higher-order application alias.
    pub type Apply<
        T: Type,
        F: AsTrait<T>,
        L1: List::AsTrait<T>,
        L2: List::AsTrait<T>,
    > = <F as Eval<T, L1, L2>>::Out;
}
```

---

## 5. The `zfn` Module Structure in Pure Rust (`Body: Eval<AllArgs...>`)

### 5.1 Standalone `zfn`

A standalone `zfn` defines a zero-sized `Body` marker (registered with
`Dtt::IsDtt<Dtt::MetaKind::Zfn>`), an `Eval<AllArgs...>` trait carrying all
arguments directly as generic parameters, and the public `Call<AllArgs...>`
alias:

```rust
pub mod Add {
    use super::*;
    use Nat::intro::*;

    pub struct Body;
    impl Dtt::Meta::Interface for Body { type Kind = Dtt::MetaKind::Zfn; }
    impl Dtt::IsDtt<Dtt::MetaKind::Zfn> for Body {}

    pub trait Eval<A: Nat::AsTrait, B: Nat::AsTrait> {
        type Out: Nat::AsTrait;
    }

    pub type Call<A: Nat::AsTrait, B: Nat::AsTrait> = <Body as Eval<A, B>>::Out;

    /* Private exhaustiveness witness `_match_0_check` (when body is a match). */

    /* One `impl Eval<...> for Body` clause per match arm (or one direct clause). */
    impl<B: Nat::AsTrait> Eval<Zero, B> for Body {
        type Out = B;
    }
    impl<K: Nat::AsTrait, B: Nat::AsTrait> Eval<Succ<K>, B> for Body
    where
        Add::Body: Add::Eval<K, B>,
    {
        type Out = Succ<Add::Call<K, B>>;
    }
}
```

### 5.2 Signature-implementing `zfn as Sig`

A `zfn as Sig` creates a local `Body` struct, implements
`Sig::Interface<TArgs...>` and `Sig::Eval<AllArgs...>` for `Body` (legal in
**any** downstream crate by RFC 2451 because `Body` is local), exposes
`AsTerm<TArgs...> = Sig::Lambda<TArgs..., Body>`, and re-exports `Sig::Eval`
directly so `Callee::Body: Callee::Eval<Args...>` works identically for both
standalone `zfn` and `zfn as Sig`:

```rust
pub mod Concat {
    use super::*;
    use List::intro::*;

    pub struct Body;
    impl Dtt::Meta::Interface for Body { type Kind = Dtt::MetaKind::Zfn; }
    impl Dtt::IsDtt<Dtt::MetaKind::Zfn> for Body {}

    impl<T: Type> ListBinOp::Interface<T> for Body {}
    pub type AsTerm<T: Type> = ListBinOp::Lambda<T, Body>;
    pub use ListBinOp::Eval;

    pub type Call<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>> =
        <Body as ListBinOp::Eval<T, L1, L2>>::Out;

    /* Private `_match_0_check` witness + `impl ListBinOp::Eval<T, ...> for Body` clauses. */
}
```

---

## 6. Fixed ABI Name Inventory

All fixed emitted names are pinned in `crates/du-t3-macros/src/convention.rs`:

| Category | Names |
|---|---|
| Kernel (`du_t3::prelude`) | `Type`, `InferType`, `TypeCheck`, `AssertEq`, `Unit`, `Unit::Tt`, `Void`, `Void::Absurd`, `Dtt` |
| Domain submodules | `formation`, `formation::seal`, `intro`, `elim`, `conv` |
| Domain traits / types | `Sealed`, `Gate`, `AsType`, `AsTrait`, `Motive`, `At`, `Matcher`, `HasElim`, `Elim`, `IH_` |
| Record / signature intro | `Interface`, `Data`, `Lambda` |
| Clause-function ABI | `Body`, `Eval`, `Out`, `Call`, `Apply`, `AsTerm` |
| Helper child modules | `_match_k`, `_match_k_check`, `_block_k` (`Capture`, `ComputeBlock`, `LocalCapture`, `__Return`), `_struct_k` (`Carrier`) |
