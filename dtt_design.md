# Dependent Type Theory Emulation in Rust

**Author:** Lev Zlotnik · 2026-10-19

---

## Design Principles

### 1. Traits emulate types; parametric traits emulate type families; types emulate terms

```rust
// a TYPE (with coordinates) — the judgement's RHS:
trait List::AsTrait { type U: Universe; type T: Type<Self::U>; }
// its LHS spelling — the type former:
struct List::AsType<U, T>(PhantomData<...>);
// TERMS — ctors and eliminators are plain structs:
struct List::Nil<U, T>;
struct List::Cons<U, T, Head, Tail>;
struct Concat::Ind<L>;                    // the eliminator term of a zfn

// a TYPE FAMILY — a parametric trait mapping a point to a type:
trait Concat::TypeFamily<L1: List::AsTrait> { type Out: List::AsTrait<..>; }
//   point L1  ↦  type Out  (the family's value at that point)

// judgement:  L: List::AsTrait<U = U, T = T>  — L is a term of List at coords (U, T)
// projection: <L as List::AsTrait>::T        — recovers a coordinate of L
```

### 2. The macro emits inlined modules — the type level does all the work

```rust
dtt! { zenum E<..>: Type<..> { .. } }              // -->
pub mod E { pub mod formation { .. } pub mod intro { .. } pub mod elim { .. } }
// formations + intros are the introductions; elim + Apply are the computations
// the macro emits; rustc verifies (WF, ATB bounds) + computes (selection + projection)
```

### 3. Sealed traits are the sum types

```rust
pub mod Domain {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}
        pub trait AsTrait: Gate + TypeCheck<AsType<U = Self::U, ..>> { .. }
    }
    pub mod intro {
        // ALL Seal/Gate/HiddenImpl implants live HERE, inside the module —
        // the only ones in existence:
        impl sealed::Seal for CtorN<..> {}
        impl Gate for CtorN<..> {}
        impl HiddenImpl for CtorN<..> { type U = ..; }
    }
    // promotion: impl<I: HiddenImpl> AsTrait for I { .. }
}
// closure: Seal unreachable downstream → only the module's ctors are members
// (a blanket alone is not closure). zstruct contrast: open via Interface + Data<I>
```

### 4. Induction and recursion: `match X as ..::AsTrait` + `IH_{Param}` codegen

```rust
// the machinery — one family per zfn, over the scrutinee's domain:
trait TypeFamily<P: Domain::AsTrait>: Domain::TypeFamily<P> {
    type Out: OutputTrait<P>;       // the zfn's return type, at point P
}
//   P                    — the scrutinee (the elimination point)
//   Domain::TypeFamily<P> — the domain's elim hook (carries InU)
//   OutputTrait<P>        — the declared return type;
//     `A = B` sugar desugars to  Eq::AsTrait<.., X = A, Y = B>

// per arm: a branch handler STRUCT owns the family impl at that ctor point —
// computation lives in impl generics:
struct {Ctor}Branch<.., IH_{Binding}>(PhantomData<...>);
impl TypeFamily<{Ctor}<.., Binding>> for {Ctor}Branch<.., IH_{Binding}> {
    type Out = ..;   // the arm's RHS, IH_{Binding} = the recursive call's fiber
}

// the eliminator term + ctor-keyed routing, double-projected:
struct Ind<.., Point>(PhantomData<...>);
impl TypeFamily<{Ctor}<.., Binding>> for Ind<.., {Ctor}<.., Binding>> {
    type Out = <{Ctor}Branch<.., Ind<.., Binding>> as TypeFamily<{Ctor}<.., Binding>>>::Out;
}

// the call surface — a projection of the family:
type Apply<Args> = <Ind<..> as TypeFamily<..>>::Out;
// IH = the recursive Name::Apply<.., Binding>; no IH variable exists in the surface
```

Two emission regimes, by scrutinee kind:

| scrutinee | regime | skeleton |
|---|---|---|
| **Eq point** (proof elimination: `Eq::congr!`, symm, trans) | **delegation** | `CTrait` total family (conclusion = `Out` ATB **at the abstract point**) + `AuxC` pub+sealed (diagonal-only iota — the **sole** value-writing sites) + blanket `impl<J: AuxC<..> + Eq::TypeFamily<H_Eq>> CTrait<..> for J { type Out = <J as AuxC<..>>::Out }` (formation: `Out` is a **projection**) + `Ind<H_Eq>` |
| **domain point** (induction on a zenum scrutinee) | **induction** | `TypeFamily<Scrut>` + branch handlers own their family impls + ctor-keyed `Ind` routing, double projection, recursion clause |

---

## User Facing eDSL

One macro, `dtt!`, multiple node kinds:

```rust
dtt! {
    // Sum Type-like structure. Closed membership only to ctors
    zenum List<U: Universe, T: Type<U>>: Type<U> {
        Nil<U, T>,
        Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
    }

    // Open memberships through `Schema::Interface`
    zstruct Schema: Type<L1> {
        type Entity: Entity + ?Sized;
        type Super: SuperType<Self::Entity>; // Dependent types!
        type CSlot: CSlot;
        type V: Sense;
        type Container: Container<Self::V>;
        type Generator: GlobalGenerator<Self::Entity, Self::CSlot, V = Self::V, Container = Self::Container>;
        type Verifier: GlobalVerifier<Self::Entity, Self::CSlot, V = Self::V>;
        const GENERATOR: Self::Generator;
        const VERIFIER: Self::Verifier;

        type SomeGAT<X: XBound>: SomeGATBound<Self>;

        fn describe() -> String;
    }

    // Type-level function definition.
    zfn Concat<
        U: Universe, T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
    >: List::AsTrait<U = U, T = T> {
        match L1 as List::AsTrait<U = U, T = T> {
            Nil<U, T> => L2,
            Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                Cons<U, T, Head, Concat::Apply<Tail, L2>> // Notice the recursive call!
        }
    }
}
```

| node | represents | emits |
|---|---|---|
| `zenum {Name}` | an inductive sum type — closed ctor set | `pub mod {Name}`: formation / intro / elim |
| `zstruct {Name}` | a record domain — open downstream membership | `pub mod {Name}`: formation / intro / elim + projections |
| `zfn {Name}` | a defined recursive computation — a type family + computation rules | `pub mod {Name}`: family / branch handlers / `Ind` / `Apply` |

### Grammar

Shared productions (node-specific productions are in Macro Emissions):

```
dtt_block    ::= "dtt!" "{" node* "}"
node         ::= zenum_def | zstruct_def | zfn_def

ident        ::= Rust identifier
level        ::= "L0" | "L1" | "L2" | "LSup" | "LProp"

expr         ::= ident                                   // U, T, L1
              | "Self" "::" ident                       // Self::V
              | ident "::" ident ("<" expr_list ">")?   // List::Nil<U, T> · Eq::Refl<..> · Concat::Apply<..>
expr_list    ::= expr ("," expr)*

bound        ::= ident ":" bound_rhs
bound_rhs    ::= "Universe"                              // U: Universe
              | "Type" "<" expr ">"                      // T: Type<U>
              | "TypeCheck" "<" expr ">"                 // Head: TypeCheck<T>
              | ident "::" "AsTrait" "<" as_args ">"     // L1: List::AsTrait<U = U, T = T>
              | expr "=" expr                            // H_Eq: L1 = L2 — hypothesis param (Eq point)
coord        ::= ident "=" expr                         // U = U
as_args      ::= (coord | expr) ("," (coord | expr))*
bound_list   ::= bound ("," bound)*
```

### What each emitted module exposes

```rust
// zenum List:
List::AsType<U, T>                  // the type former (the LHS spelling)
List::AsTrait                       // the bound:  L: List::AsTrait<U = U, T = T>
List::Nil<U, T>  List::Cons<..>     // the terms
List::TypeFamily<P>                 // the elim hook (zfn machinery targets this)

// zstruct Schema:
Schema::AsType<Fields..>             // the parameterized index
Schema::AsTrait                      // the bound; the carrier term is Data<I>
Schema::Interface                    // DOWNSTREAM IMPL TARGET:
                                    //   impl Schema::Interface for MySchema { .. }
Schema::Data<I>                      // the carrier: Schema::Data<MySchema> : Schema::AsTrait
Schema::Entity<D>  Schema::V<D>  Schema::SomeGAT<D, X>  ..   // projection aliases (free fns/aliases at mod root)
Schema::TypeFamily<P>
Schema::GENERATOR  Schema::VERIFIER

// zfn Name:
Name::Apply<Args>                    // THE call surface — a hypothesis IS an argument

// Eq (foundational zenum):
Eq::AsTrait  Eq::AsType  Eq::Refl    Eq::TypeFamily  Eq::congr!(..)
```

### The downstream contract

```rust
// bound:      L: List::AsTrait<U = U, T = T>
//             H_Eq: Eq::AsTrait<X = L1, Y = L2>       (hypothesis params; `H_`-prefixed)
// term:       List::Cons<..>, Eq::Refl<U, T, X>
// projection: <P as Eq::AsTrait>::X / ::Y
// NEVER:      impl List::AsTrait / impl Eq::AsTrait / impl Eq::J downstream
//             (every path passes Seal → unreachable)
```

### Integration with the rest of a user program

```rust
// proof-by-compilation: assert the computed equality in a where-clause —
// it compiles iff the emitted aliases normalized to the expected term
fn check()
where
    {Name}::Apply<{Args}>: Assert<Eq::Refl<{U}, {T}, {Expected}>>,
{}
check();

// zstruct: the value level meets the type level at Data / Interface —
// Data<I> is an ordinary Rust struct; its consts/fns forward to the instance
impl Schema::Interface for MySchema { type Entity = E; .. }
Schema::Data<MySchema>
```

---

## Foundational Types/Traits

Hand-written kernel, not macro output:

```rust
pub trait Universe {}
pub trait Type<U: Universe> {}
pub trait InferType { type U: Universe; type Type: Type<Self::U>; }  // single-valued: a term ∈ ONE domain
pub trait TypeCheck<Ty>: InferType<Type = Ty> {}                      // the term judgement  X : T
impl<T: InferType> TypeCheck<<T as InferType>::Type> for T {}
pub trait TypeFamily { type InU: Universe; type OutU: Universe; }
pub trait Assert<T> {}
impl<T> Assert<T> for T {}
```

### `trait Universe` — the level ladder

```rust
// L0 | L1 | L2 | LSup | LProp
// LMax / LSucc as binary type-level functions. LProp ABSORBS:
impl LSuccRhs for LProp { type Out = LProp; }
impl<L: Intro> LMaxRhs<L> for LProp { type Out = LProp; }
impl LMaxRhs<LProp> for L0 { type Out = LProp; }      // … all rows absorb
// Eq lives at LProp (impredicative by omission)
```

### `mod Eq`

```rust
pub mod Eq {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub trait AsTrait: Eq::Gate + TypeCheck<Eq::AsType<Self::U, Self::T, Self::X, Self::Y>> {
            type U: Universe;
            type T: Type<Self::U>;
            type X: TypeCheck<Self::T>;
            type Y: TypeCheck<Self::T>;
        }
        pub trait J: Eq::Gate {
            type U: Universe;
            type T: Type<Self::U>;
            type X: TypeCheck<Self::T>;
            type Y: TypeCheck<Self::T>;
        }

        pub struct AsType<U: Universe, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>(
            PhantomData<...>,
        );
        impl<U: Universe, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>> crate::Type<LProp>
            for Eq::AsType<U, T, X, Y> {}

        impl<I: Eq::J> Eq::AsTrait for I {
            type U = <I as Eq::J>::U;
            type T = <I as Eq::J>::T;
            type X = <I as Eq::J>::X;
            type Y = <I as Eq::J>::Y;
        }
    }
    pub use formation::{AsType, AsTrait};

    pub mod intro {
        pub struct Refl<U, T, X>(PhantomData<...>);
        impl<U: Universe, T: Type<U>, X: TypeCheck<T>> Eq::sealed::Seal for Eq::Refl<U, T, X> {}
        impl<U: Universe, T: Type<U>, X: TypeCheck<T>> Eq::Gate for Eq::Refl<U, T, X> {}
        impl<U: Universe, T: Type<U>, X: TypeCheck<T>> Eq::J for Eq::Refl<U, T, X> {
            type U = U;
            type T = T;
            type X = X;
            type Y = X;                                   // ← UIP, as an ATB implant
        }
    }
    pub use intro::{Refl};

    pub mod elim {
        pub trait TypeFamily<P: Eq::AsTrait>:
            crate::TypeFamily<InU = LProp>
        {}
    }
    pub use elim::{TypeFamily};
}
```

### `Eq::congr!()`

```
Eq.congr : (x y : T) → (p : x = y) → (f : T → S) → f x = f y
```

```rust
// surface:
Eq::congr!(H_Eq: A = B, Z => F<..., Z>: Type<U1>)      // Z may appear in ANY bound position within F
// Spiritually equivalent to -
match H_Eq as Eq::AsTrait<X = A, Y = B> {
    Eq::Refl<H_Eq::U, H_Eq::T, H_Eq::X> => Eq::Refl<U1, <F<H_Eq::X> as InferType>::Type, F<..., H_Eq::X>>
}
//   + `Y = X` diagonal where-clauses wherever necessary (placement: Emission laws 4, 7, 8)
// but not really the same emission. It doesn't emit a match statement,
// it emits the already lowered `mod` computation with `Y = X` where clauses everywhere that matters.
```

What the lowered `mod` computation is — the **delegation regime**:

```rust
// localized at the congr! site:
pub trait CTrait<{sibling params}, H_Eq: Eq::AsTrait<X = A, Y = B>>: Eq::TypeFamily<H_Eq> {
    // the conclusion — stated as ATBs at the ABSTRACT point, two-sided:
    type Out: Eq::AsTrait<
        U = {U},
        T = <F<A> as InferType>::Type,
        X = F<..., A>,
        Y = F<..., B>,
    >;
}

pub struct Ind<H_Eq: Eq::AsTrait>(PhantomData<...>);   // the eliminator term

// AuxC — pub+sealed; the IOTA site, the SOLE value-writing site:
pub trait AuxC<{same params, H_Eq}>: seal::AuxSeal {
    type Out: Eq::AsTrait<{same conclusion}>;   // the SAME bound as CTrait's
}
// iota — DIAGONAL ONLY, at the Refl point; closes by Refl's Y = X implant:
impl<{..}, X: {A's bound}> AuxC<{..}, X, X, Eq::Refl<{U}, {T}, X>> for Ind<Eq::Refl<{U}, {T}, X>> {
    type Out = Eq::Refl<{U}, <F<X> as InferType>::Type, F<..., X>>;
}

// formation — TOTAL: every AuxC member is a CTrait member, at ANY point.
// `Out` is a PROJECTION, never a value at an abstract point:
impl<{..}, H_Eq: Eq::AsTrait<X = A, Y = B>, J: AuxC<{..}, H_Eq> + Eq::TypeFamily<H_Eq>>
    CTrait<{..}, H_Eq> for J
{
    type Out = <J as AuxC<{..}, H_Eq>>::Out;
}
```

---

## Macro Emissions

### `zstruct`

BNF:

```
zstruct_def  ::= "zstruct" ident ("<" bound_list ">")? ":" "Type" "<" level ">" "{" member* "}"
member       ::= "type" ident ":" trait_bound ";"                       // field as associated type
              | "type" ident "<" bound_list ">" ":" trait_bound ";"     // method-as-GAT
              | "const" ident ":" expr ";"                              // may be Self::Field
              | "fn" ident "(" fn_params ")" "->" expr ";"
trait_bound  ::= ident ("+" ident)* ("<" assoc_args ">")? ("+ ?Sized")?
assoc_args   ::= (assoc | expr) ("," (assoc | expr))*
assoc        ::= ident "=" expr
fn_params    ::= (ident ":" expr ("," ident ":" expr)*)?
```

The translation template:

```rust
zstruct Record: Type<{Level}> {
    type {Field}: {Bound};
    const {CONST}: {TypeOfBoundConst}; // Could be `Self::Field`
    type {GatAsFn}<{GatArgs}>: {GatTraitBound}<Self, {GatArgs}>;
    fn {function}(...) -> ...;
};
// -->
pub mod Record {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub struct AsType<{Fields as Params}>(PhantomData<...>);       // ← PARAMETERIZED
        impl<{Fields}> crate::Type<{Level}> for AsType<{Fields}> {}

        pub trait AsTrait: Gate + TypeCheck<AsType<{Fields as Params}>> {
            type {Field}: {Bound};
            const {CONST}: {TypeOfBoundConst}; // Could be `Self::Field`
            type {GatAsFn}<{GatArgs}>: {GatTraitBound}<Self, {GatArgs}>;
            fn {function}(...) -> ...;
        }
    }
    pub use formation::{AsType, AsTrait};

    pub mod intro {
        pub trait Interface {
            type {Field}: {Bound};
            const {CONST}: {TypeOfBoundConst}; // Could be `Self::Field`
            type {GatAsFn}<{GatArgs}>: {GatTraitBound}<Self, {GatArgs}>;
            fn {function}(...) -> ...;
        }

        pub struct Data<I: Interface>(PhantomData<...>);                       // the carrier
        impl<I: Interface> InferType for Data<I> {
            type Type = AsType<I::{Field}, ...>;                           // ← the index, from the instance
        }
        impl<I: Interface> AsTrait for Data<I> {
            type {Field} = <I as Interface>::{Field};                        // projections = conversion rules
            type {GatAsFn}<{GatArgs}> = <I as Interface>::{GatAsFn}<{GatArgs}>;
        }
        impl<I: Interface> Data<I> {
            const {CONST}: {TypeOfBoundConst} = <I as Interface>::{CONST};
            fn {function}(...) -> ... {
                <I as Interface>::function(...)
            }
        }
    }
    pub use intro::{Data, Interface};

    pub mod elim {
        pub trait TypeFamily<P: AsTrait>: dtt::TypeFamily<InU = {Level}> {}
    }
    pub use elim::{TypeFamily};

    pub type {Field}<D> = <D as AsTrait>::Field;
    pub type {GatAsFn}<D, {GatArgs}> = <D as AsTrait>::{GatAsFn}<{GatArgs}>;
    fn {function}<D: AsTrait>(...) -> ... {
        <D as AsTrait>::function(...)
    }
}
```

Example usage — `zstruct Schema`:

```rust
dtt! {
    zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L1> {
        type Container: Container<Value = V>;
        type Generator: GlobalGenerator<E, V = V, Container = Self::Container>;
        const GENERATOR: Self::Generator;
        fn describe() -> String;
        type MethodAsGAT<X: XTrait>: RetType<Self>;
    }
}
```

```rust
pub mod Schema {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub struct AsType<E, V>(PhantomData<...>);
        impl<E: Entity + ?Sized, V: Sense> crate::Type<L1> for AsType<E, V> {}

        pub trait AsTrait: Gate + TypeCheck<AsType<Self::E, Self::V>> {
            type E: Entity + ?Sized;
            type V: Sense;
            type Container: Container<Value = Self::V>;
            type Generator: GlobalGenerator<Self::E, V = Self::V, Container = Self::Container>;
            const GENERATOR: Self::Generator;
            fn describe() -> String;
            type MethodAsGAT<X: XTrait>: RetType<Self>;
        }
    }
    pub use formation::{AsType, AsTrait};

    pub mod intro {
        pub trait Interface<E: Entity + ?Sized, V: Sense> {
            type E: Entity + ?Sized;
            type V: Sense;
            type Container: Container<Value = Self::V>;
            type Generator: GlobalGenerator<Self::E, V = Self::V, Container = Self::Container>;
            const GENERATOR: Self::Generator;
            fn describe() -> String;
            type MethodAsGAT<X: XTrait>: RetType<Self>;
        }

        pub struct Data<I: Interface>(PhantomData<...>);
        impl<I: Interface> sealed::Seal for Data<I> {}
        impl<I: Interface> Gate for Data<I> {}              // AsTrait: Gate forces them
        impl<I: Interface> InferType for Data<I> {
            type U = L1;
            type Type = AsType<I::E, I::V>;
        }
        impl<I: Interface> AsTrait for Data<I> {
            type E = <I as Inteface>::E;
            type V = <I as Inteface>::V;
            type Container = <I as Interface>::Container;
            type Generator = <I as Interface>::Generator;
            const GENERATOR: Self::Generator = <I as Interface>::GENERATOR;
            fn describe() -> String { <I as Interface>::describe() }
            type MethodAsGAT<X: XTrait> = <I as Interface>::MethodAsGAT<X: XTrait>;
        }
    }
    pub use intro::{Data, Interface};

    pub mod elim {
        pub trait TypeFamily<P: AsTrait>: dtt::TypeFamily<InU = L1> {}
    }
    pub use elim::TypeFamily;

    pub type E<D> = <D as AsTrait>::E;
    pub type V<D> = <D as AsTrait>::V;
    pub type Container<D> = <D as AsTrait>::Container;
    pub fn describe<D: AsTrait>() -> String {
        <D as AsTrait>::describe()
    }
    pub type MethodAsGAT<D, X> = <D as AsTrait>::MethodAsGAT<X>;
}
```

Acceptance test (index recoverability):

```rust
// user:
impl Schema::Interface for MySchema { type Entity = E; type V = V0; ... }
// then:
Schema::Data<MySchema>: TypeCheck<Schema::AsType<E, V0, ...>>        // coords PINNED
<Schema::Data<MySchema> as Schema::AsTrait>::Entity  ↝  E            // normalizes
Schema::Entity<Data<MySchema>> ↝  E                                  // normalizes
// etc...
```

### `zenum`

BNF:

```
zenum_def    ::= "zenum" ident ("<" bound_list ">")? ":" "Type" "<" level ">" "{" ctor ("," ctor)* ","? "}"
ctor         ::= ident ("<" bound_list ">")? (":" ident "::" "AsTrait" "<" expr_list ">")?
// ctor without a `:` target defaults to Domain::AsTrait<{FormArgs}>
```

The translation template:

```rust
zenum Domain<{FormArgs}>: Type<{Level}> {
    // default ctor target `: Domain::AsTrait<{FromArgs}>`
    Ctor{N}<{CtorArgs}>,
    // Specific ctor target, e.g. `Refl<U, T, X>: Eq::AsTrait<U, T, X, X>`
    Ctor{M}<{CtorArgs}>: Domain::AsTrait<{FormForCtor{M}}>
    // ...
};
// -->
pub mod Domain {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}
        pub trait AsTrait: Gate + TypeCheck<AsType<{Coord} = Self::{Coord}>> {
            type {Coord}: {Bound};                     // the domain's formation coords
            ...
        }
        pub struct AsType<{FormArgs}>(PhantomData<...>);
        impl<{FormArgs}> crate::Type<{Level}> for AsType<{FormArgs}> {}
        // promotion:
        impl<I: HiddenImpl> AsTrait for I {
            type {Coord} = <I as HiddenImpl>::{Coord};
        }
    }

    pub use formation::{AsTrait, AsType};

    pub mod intro {
        pub struct Ctor{N}<{CtorArgs}>(PhantomData<...>); // for Ctor{N} in Ctors
        // per ctor — INSIDE the module (the only Seal implants in existence):
        impl<{CtorArgs}> sealed::Seal for Ctor{N}<{CtorArgs}> where {Bounds} {}
        impl<{CtorArgs}> Gate for Ctor{N}<{CtorArgs}> where {Bounds} {}
        impl<{CtorArgs}> HiddenImpl for Ctor{N}<{CtorArgs}> where {Bounds} {
            type {Coord} = {IntroRule(CtorArgs)};       // Eq/Refl:  type Y = X   ← UIP implant
        }
        // per ctor - implement `InferType`
        impl<{CtorArgs}> dtt::InferType for Ctor{N}<{CtorArgs}> where {Bounds} {
            type U = ...;
            type Type = AsType<{IntroRule(CtorArgs)}>;
        }
    }

    pub use intro::{Ctor{N}}; // for Ctor{N} in Ctors


    pub mod elim {
        pub trait TypeFamily<P: super::AsTrait>:
            crate::TypeFamily<InU = <P as super::AsTrait>::U>
        {}
    }

    pub use elim::TypeFamily;
}
```

Example usage — `zenum List`:

```rust
dtt! {
    zenum List<U: Universe, T: Type<U>>: Type<U> {
        Nil<U, T>,
        Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
    }
}
// Emits:
pub mod List {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub trait AsTrait: Gate + TypeCheck<AsType<U = Self::U, T = Self::T>> {
            type U: Universe;
            type T: Type<Self::U>;
        }
        pub trait HiddenImpl: Gate {
            type U: Universe;
            type T: Type<Self::U>;
        }

        pub struct AsType<U: Universe, T: Type<U>>(PhantomData<...>);
        impl<U: Universe, T: Type<U>> crate::Type<U> for AsType<U, T> {}

        impl<I: HiddenImpl> AsTrait for I {
            type U = <I as HiddenImpl>::U;
            type T = <I as HiddenImpl>::T;
        }
    }
    pub use formation::{AsTrait, AsType};

    pub mod intro {
        pub struct Nil<U, T>(PhantomData<...>);
        pub struct Cons<U, T, Head, Tail>(PhantomData<...>);

        impl<U: Universe, T: Type<U>> sealed::Seal for Nil<U, T> {}
        impl<U: Universe, T: Type<U>> Gate for Nil<U, T> {}
        impl<U: Universe, T: Type<U>> HiddenImpl for Nil<U, T> {
            type U = U;
            type T = T;
        }
        impl<U: Universe, T: Type<U>> InferType for Nil<U, T> {
            type U = U;
            type Type = AsType<U, T>;
        }

        impl<U: Universe, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            sealed::Seal for Cons<U, T, Head, Tail>
        {}
        impl<U: Universe, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            Gate for Cons<U, T, Head, Tail>
        {}
        impl<U: Universe, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            HiddenImpl for Cons<U, T, Head, Tail>
        {
            type U = U;
            type T = T;
        }
        impl<U: Universe, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            InferType for Cons<U, T, Head, Tail>
        {
            type U = U;
            type Type = AsType<U, T>;
        }
    }
    pub use intro::{Cons, Nil};

    pub mod elim {
        pub trait TypeFamily<P: super::AsTrait>:
            crate::TypeFamily<InU = <P as super::AsTrait>::U>
        {}
    }
    pub use elim::TypeFamily;
}
```

### `zfn`

BNF:

```
zfn_def      ::= "zfn" ident "<" bound_list ">" ":" ret_type "{" body "}"
ret_type     ::= expr "=" expr                          // Eq sugar → Eq::AsTrait<X = lhs, Y = rhs>
              | ident "::" "AsTrait" "<" as_args ">"    // general: any domain
body         ::= match | tactic
match        ::= "match" ident "as" ident "::" "AsTrait" "<" as_args ">" "{" arm* "}"
arm          ::= ident "::" ident ("<" arm_arg ("," arm_arg)* ">")? "=>" arm_rhs ","
arm_arg      ::= expr                                   // an existing param, re-instantiated
              | ident ":" bound                          // a fresh pattern binding
arm_rhs      ::= expr | tactic
tactic       ::= congr
congr        ::= "Eq::congr!" "(" expr ":" expr "=" expr ","
                 ident "=>" expr (":" expr)? ")"
// an arm_rhs expr naming the zfn's own Apply = the recursive call = the IH
```

Ident keying — the macro reads the surface; every emitted ident is a surface
ident or minted by a fixed rule:

| emitted slot | key |
|---|---|
| emission module · alias | `pub mod {Name}` — the zfn's name verbatim · `pub type Apply` — outside identifier `{Name}::Apply<Args>` |
| family / `Ind` / alias generics | the zfn's params verbatim: `U, T, L1, L2` · `U, T, L, L1, L2` |
| delegation Eq-point generic | the hypothesis ident: `H_Eq` |
| handler generics | the arm's pattern bindings: `Head, Tail` |
| `IH_{Binding}` | minted: the recursive-call slot, from `Name::Apply<.., Binding>`; instantiated `Ind<.., Binding>` |
| delegation Refl-diagonal binder | the Eq `X` coord ident, reused (the diagonal is "H_Eq's X") — TODO 11 |
| `Ind`, `CTrait`, `AuxC`, `{Ctor}Branch`, `seal::AuxSeal` | regime names |

#### `Concat` — domain point · induction

Example usage:

```rust
dtt! {
    zfn Concat<U: Universe, T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
    >: List::AsTrait<U = U, T = T>
    {
        match L1 as List::AsTrait<U = U, T = T> {
            List::Nil<U, T> => L2,
            List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                List::Cons<U, T, Head, Concat::Apply<U, T, Tail, L2>>, // Notice the recursive application!
        }
    }
}
```

Emitted (TODO 12):

```rust
pub mod Concat {
    use super::*;
    use core::marker::PhantomData;

    // family — the return type at the abstract point; codomain coords read
    // off the scrutinee's ATBs
    pub trait TypeFamily<L1: List::AsTrait>: List::TypeFamily<L1> {
        type Out: List::AsTrait<
            U = <L1 as List::AsTrait>::U,
            T = <L1 as List::AsTrait>::T,
        >;
    }

    // branch handlers — one per ctor arm; the handler owns its family impl
    pub struct NilBranch<U, T, L2>(PhantomData<...>);
    impl<U: Universe, T: Type<U>, L2: List::AsTrait<U = U, T = T>> dtt::TypeFamily
        for NilBranch<U, T, L2>
    {
        type InU = U;
        type OutU = U;
    }
    impl<U: Universe, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
        List::TypeFamily<List::Nil<U, T>> for NilBranch<U, T, L2>
    {}
    // Nil arm: Concat(Nil, L2) = L2
    impl<U: Universe, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
        Concat::TypeFamily<List::Nil<U, T>> for NilBranch<U, T, L2>
    {
        type Out = L2;
    }

    pub struct ConsBranch<U, T, L2, Head, Tail, IH_Tail>(
        PhantomData<...>,
    );
    impl<
        U: Universe,
        T: Type<U>,
        L2: List::AsTrait<U = U, T = T>,
        Head: TypeCheck<T>,
        Tail: List::AsTrait<U = U, T = T>,
        IH_Tail: Concat::TypeFamily<Tail>,
    > dtt::TypeFamily for ConsBranch<U, T, L2, Head, Tail, IH_Tail>
    {
        type InU = U;
        type OutU = U;
    }
    impl<
        U: Universe,
        T: Type<U>,
        L2: List::AsTrait<U = U, T = T>,
        Head: TypeCheck<T>,
        Tail: List::AsTrait<U = U, T = T>,
        IH_Tail: Concat::TypeFamily<Tail>,
    > List::TypeFamily<List::Cons<U, T, Head, Tail>>
        for ConsBranch<U, T, L2, Head, Tail, IH_Tail>
    {}
    // Cons arm: Concat(Cons<Head, Tail>, L2) = Cons<Head, Concat(Tail, L2)>
    impl<
        U: Universe,
        T: Type<U>,
        L2: List::AsTrait<U = U, T = T>,
        Head: TypeCheck<T>,
        Tail: List::AsTrait<U = U, T = T>,
        IH_Tail: Concat::TypeFamily<Tail>,
    > Concat::TypeFamily<List::Cons<U, T, Head, Tail>>
        for ConsBranch<U, T, L2, Head, Tail, IH_Tail>
    {
        // IH slot: the family fiber at Tail (double projection)
        type Out = List::Cons<
            U,
            T,
            Head,
            <IH_Tail as Concat::TypeFamily<Tail>>::Out,
        >;
    }

    // Ind — the eliminator term; the fixed argument L2 is carried by it
    pub struct Ind<L2: List::AsTrait, L1: List::AsTrait>(PhantomData<...>);

    impl<L2: List::AsTrait, L1: List::AsTrait> dtt::TypeFamily for Ind<L2, L1> {
        type InU = <L1 as List::AsTrait>::U;
        type OutU = <L1 as List::AsTrait>::U;
    }
    impl<L2: List::AsTrait, L1: List::AsTrait> List::TypeFamily<L1> for Ind<L2, L1> {}

    // routing — Nil
    impl<U: Universe, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
        Concat::TypeFamily<List::Nil<U, T>> for Ind<L2, List::Nil<U, T>>
    {
        // double projection — the handler is the carrier
        type Out =
            <NilBranch<U, T, L2> as Concat::TypeFamily<List::Nil<U, T>>>::Out;
    }

    // routing — Cons
    impl<
        U: Universe,
        T: Type<U>,
        L2: List::AsTrait<U = U, T = T>,
        Head: TypeCheck<T>,
        Tail: List::AsTrait<U = U, T = T>,
    > Concat::TypeFamily<List::Cons<U, T, Head, Tail>>
        for Ind<L2, List::Cons<U, T, Head, Tail>>
    where
        // recursion clause — abstract Tail: selection cannot fire, assumed
        Ind<L2, Tail>: Concat::TypeFamily<Tail>,
    {
        // IH slot = the recursive TERM (a struct application, formation-free)
        type Out = <ConsBranch<U, T, L2, Head, Tail, Ind<L2, Tail>>
            as Concat::TypeFamily<List::Cons<U, T, Head, Tail>>>::Out;
    }

    // the computation alias — the call surface: Concat::Apply<U, T, L1, L2>
    pub type Apply<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
    > = <Ind<L2, L1> as Concat::TypeFamily<L1>>::Out;
}
```

#### `ConcatCongr` — Eq point · delegation

Example usage:

```rust
dtt! {
    zfn ConcatCongr<
        U: Universe, T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
        H_Eq: L1 = L2,
    >: Concat::Apply<U, T, L, L1> = Concat::Apply<U, T, L, L2>
    {
        Eq::congr!(H_Eq: L1 = L2, Z => Concat::Apply<U, T, L, Z>)
    }
}
```

Emitted:

```rust
pub mod ConcatCongr {
    use super::*;
    use core::marker::PhantomData;

    // family — TOTAL. The conclusion (the zfn's return type) stated as ATBs
    // at the ABSTRACT point; values live only in AuxC's diagonal iota.
    pub trait CTrait<
        U: Universe,
        T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
        H_Eq: Eq::AsTrait<X = L1, Y = L2>,
    >: Eq::TypeFamily<H_Eq>
    {
        type Out: Eq::AsTrait<
            U = U,
            T = List::AsType<U, T>,
            X = Concat::Apply<U, T, L, L1>,
            Y = Concat::Apply<U, T, L, L2>,
        >;
    }

    // eliminator term
    pub struct Ind<H_Eq: Eq::AsTrait>(PhantomData<...>);
    impl<H_Eq: Eq::AsTrait> dtt::TypeFamily for Ind<H_Eq> {
        type InU = <H_Eq as Eq::AsTrait>::U;
        type OutU = LProp;
    }
    impl<H_Eq: Eq::AsTrait> Eq::TypeFamily<H_Eq> for Ind<H_Eq> {}

    // AuxC — pub, SEALED: the iota site, the SOLE value-writing site
    pub mod seal {
        pub(super) trait AuxSeal {}
    }
    pub trait AuxC<
        U: Universe,
        T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
        H_Eq: Eq::AsTrait<X = L1, Y = L2>,
    >: seal::AuxSeal
    {
        type Out: Eq::AsTrait<
            U = U,
            T = List::AsType<U, T>,
            X = Concat::Apply<U, T, L, L1>,
            Y = Concat::Apply<U, T, L, L2>,
        >;
    }

    // iota — DIAGONAL only, at the Refl point; the binder is the Eq X coord
    // (H_Eq's X). Closes by Refl's Y = X implant.
    impl<
        U: Universe,
        T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        X: List::AsTrait<U = U, T = T>,
    > seal::AuxSeal for Ind<Eq::Refl<U, List::AsType<U, T>, X>> {}

    impl<
        U: Universe,
        T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        X: List::AsTrait<U = U, T = T>,
    > AuxC<U, T, L, X, X, Eq::Refl<U, List::AsType<U, T>, X>>
        for Ind<Eq::Refl<U, List::AsType<U, T>, X>>
    {
        type Out = Eq::Refl<U, List::AsType<U, T>, Concat::Apply<U, T, L, X>>;
    }

    // formation — TOTAL: every AuxC member is a CTrait member, at ANY point.
    // `Out` is a PROJECTION, never a value at an abstract point.
    impl<
        U: Universe,
        T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
        H_Eq: Eq::AsTrait<X = L1, Y = L2>,
        J: AuxC<U, T, L, L1, L2, H_Eq> + Eq::TypeFamily<H_Eq>,
    > CTrait<U, T, L, L1, L2, H_Eq> for J
    {
        type Out = <J as AuxC<U, T, L, L1, L2, H_Eq>>::Out;
    }

    // the computation alias — the call surface: ConcatCongr::Apply<...>
    pub type Apply<
        U: Universe,
        T: Type<U>,
        L: List::AsTrait<U = U, T = T>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>,
        H_Eq: Eq::AsTrait<X = L1, Y = L2>,
    > = <Ind<H_Eq> as CTrait<U, T, L, L1, L2, H_Eq>>::Out;
}
```

#### `ToSchema` — domain point · induction into a zstruct codomain

Example usage:

```rust
dtt! {
    zfn ToSchema<Kind: SchemaKind::AsTrait>: Schema::AsTrait
    {
        match Kind as SchemaKind::AsTrait {
            // TODO 9: SchemaKind's ctor set is unruled — the arms are undefined
        }
    }
}
```

Emitted skeleton (regime: induction, per `Concat`; everything below the family
and the alias is TODO 9 — `SchemaKind`'s coords and ctors and the arm bodies are
unruled; arm values are presumably `Schema::Data<{I}>` carriers for concrete
instances — unruled):

```rust
pub mod ToSchema {
    use super::*;
    use core::marker::PhantomData;

    // family — the return type at the abstract point
    pub trait TypeFamily<Kind: SchemaKind::AsTrait>: SchemaKind::TypeFamily<Kind> {
        type Out: Schema::AsTrait;
    }

    // TODO 9: branch handlers — one per SchemaKind ctor; the handler owns its
    // family impl, IH_{Binding} if the match recurses:
    // pub struct {Ctor}Branch<.., IH_{Binding}>(PhantomData<...>);
    // impl TypeFamily<{Ctor}<..>> for {Ctor}Branch<..> { type Out = ..; }

    // Ind — the eliminator term; ctor-keyed routing, double projection
    pub struct Ind<Kind: SchemaKind::AsTrait>(PhantomData<...>);
    // TODO 9: dtt::TypeFamily + SchemaKind::TypeFamily impls (coords unruled)

    // the computation alias — the call surface: ToSchema::Apply<Kind>
    pub type Apply<Kind: SchemaKind::AsTrait> =
        <Ind<Kind> as ToSchema::TypeFamily<Kind>>::Out;
}
```

### Emission laws (the macro must encode each)

1. **Closure** = seal in supertrait position + all implants inside the module. A blanket alone is **not** closure (coherence *refutes* overlap → rogue impls legal).
2. **E0446**: a pub trait's ATBs/blankets never route through a private trait → gates are pub+sealed, never private.
3. **E0221**: no same-named ATBs across a supertrait edge → parallel traits + blanket mapping, never supertrait routing of coords.
4. **Poison law**: an assumed obligation whose trait ref exactly matches a projection needed for normalization **sticks it** (param-env candidates beat impl selection). Assume only at abstract points; never at ctor-shaped points; symmetric sticks are benign.
5. **IH = the recursive `Name::Apply` at the binding.** Nothing else exists in the surface; the macro codegens `IH_{Binding}` in the branch's struct.
6. **Double projection**: `Out` ATBs bound to codomain *terms*; a branch handler is the carrier, its own `::Out` is the fiber. Direct instance-as-`Out` is E0277.
7. **UIP = `Refl`'s implant `Y = X`** — consumed inside handlers where it is free; never assumed, never demanded at abstract points.
8. **Values live only where writable** — diagonal/iota sites and normalization arms; projections everywhere else; never a value at an abstract point.
9. **Absorption ladder**: every clause lives on an impl that owns its variables; concrete call sites discharge by cascading selection+normalization.
10. **Emission never mints**: a generic param named after a module (`Eq`; proof params are `H_`-prefixed) · an equality assumption (no grammar position exists) · transport (MLTT parity, not a gap).
11. **Self-discharging callees**: guardedness of hand-rolled callees spelled by the caller at pattern-binding bounds where needed.

---

## TODOs

```
TODO 1   HiddenImpl/J hiddenness. To figure out what works — we need
         `HiddenImpl`/`J` hidden from the user and `AsTrait` public.
         (pub + sealed gates; private fails E0446 at the promotion blanket.)
TODO 2   zstruct elements — open question (see chat).
TODO 3   [PARKED] passable Π — `Lambda: Type<U>` points; zfn types as args.
TODO 4   [PARKED] LProp — proof irrelevance / Prop-tier semantics.
TODO 5   Seal path: `intro`'s `sealed::Seal` impls vs the formation-private
         `mod sealed` — hoist `sealed` to the Domain root? (predicted E0603.)
TODO 6   Promotion blanket `impl<I: HiddenImpl> AsTrait for I` vs the
         `AsTrait: TypeCheck<AsType<Self coords>>` supertrait — does
         HiddenImpl need `InferType<Type = AsType<Self coords>>`?
         (predicted E0277.)
TODO 7   zstruct `AsTrait: Gate`: the template gives `Data<I>` no Seal/Gate
         impls — add them, or drop Gate from zstruct AsTrait?
TODO 8   `zstruct Schema` surface: `const GENERATOR: Self::Generator`
         references a `Generator` member that no member declares — surface
         bug, or missing member?
TODO 9   ToSchema: `SchemaKind` (coords + ctor set) and the arm bodies
         (presumably `Schema::Data<{I}>` carriers?) — unruled; skeleton only.
TODO 10  congr! nested-site module naming — a congr! inside a zfn arm (when
         it is not the whole zfn): what is the emitted module's name?
TODO 11  ConcatCongr delegation iota: the Refl-diagonal binder — keyed here
         to `X` (the Eq X coord, an existing ident, per your challenge);
         confirm or re-rule.
TODO 12  Concat emission re-key (ruling-a module naming; `L2` carried by `Ind`)
         — compile pending.
```
