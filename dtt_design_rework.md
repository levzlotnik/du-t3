# Big Changes to the Design

## Changes to Univ Levels

Ideally we should make it so we can make a very clear API for doing the following operations:

```rust
// Type level computation of universe levels:
type InU<U, T, L1, L2> = univ::Max<U, univ::Max<univ::OfTerm<L1>, univ::OfTerm<L1>>>;
type OutU<U, T, L1, L2> = univ::OfType<List::AsType<U, T>>;
```

so to accomodate:

```rust
pub mod univ {
    mod seal { pub trait SealUniv {} }
    pub trait Univ: seal::SealUniv {}

    pub mod algebra {
        // We'll cap our universe levels for now up to level 2
        // so we can avoid Girard's paradox when we make type ctors
        // but not further
        pub struct L0; // Prop = Sort 0
        pub struct L1; // Type 0 = Sort 1. Prop: Sort 1; <simple types>: Sort 1
        pub struct L2; // Type 1 = Sort 2.
        impl Univ for L0;
        impl Univ for L1;
        impl Univ for L2;

        mod seal { pub trait SealedLSucc {}; pub trait SealedLMax {} }

        pub trait LSucc: Univ + seal::Sealed { type Out: Univ; }
        impl seal::SealedLSucc for {L0,L1} {} // NOT L2.
        impl LSucc for L0 { type Out = L1; }
        impl LSucc for L1 { type Out = L2; }

        impl LMax<Other: Univ>: Univ + SealedLMax { type Out: Univ; }
        impl LMax<L0> for L0 { type Out = L0; }
        impl LMax<L0> for L1 { type Out = L1; }
        impl LMax<L0> for L2 { type Out = L2; }
        impl LMax<L1> for L0 { type Out = L1; }
        impl LMax<L1> for L1 { type Out = L1; }
        impl LMax<L1> for L2 { type Out = L2; }
        impl LMax<L2> for L0 { type Out = L2; }
        impl LMax<L2> for L1 { type Out = L2; }
        impl LMax<L2> for L2 { type Out = L2; }
    }

    pub use algebra::{L0, L1, L2, LSucc, LMax};

    // All the universe algebra shit
    pub type Max<U: Univ, V: algebra::LMax<U>> = <V as algebra::LMax<U>>::Out;
    pub type Succ<U: algebra::LSucc> = <U as algebra::LSucc>::Out;
    // ...

    // Type universes
    pub trait InferUniv {
        type Univ: Univ;
    }
    impl<T: InferUniv> Sort<T::Univ> for T {}

    pub trait Prop: Sort<L0> {}
    pub trait Type<U: algebra::LSucc>: Sort<Succ<U>> {}

    pub trait InferProp {
        type Prop: Prop;
    }
    pub trait PropCheck<P: InferProp>: InferProp<Prop = P> {}
    impl<Proof: InferProp> PropCheck<Proof::Prop> for Proof {}

    pub trait InferType {
        type Univ: LSucc;
        type Type: Type<Self::Univ>;
    }
    pub trait TypeCheck<T: InferUniv>: InferType<Univ = T::Univ, Type = T> {}
    impl<Term: InferType> TypeCheck<Term::Type> for Term {}

    pub type OfTerm<Term: InferType> = <Term as InferType>::Univ;
    pub type OfType<Type: InferUniv> = <Type as InferUniv>::Univ;
    // No need to do `OfProp` since that's always L0

    pub trait TypeFamily {
        type InU: Univ;
        type OutU: Univ;
    }

    pub trait PropFamily {
        type InU: Univ;
    }
}
pub use univ::{Univ, InferUniv, Prop, Sort, Type, InferType, TypeCheck, TypeFamily};
pub use univ::algebra::{LSucc, LMax};
pub type TypeOf<Term: InferType> = <Term as InferType>::Type;

// Leave the universe algebra (including L0,L1,L2) and `Of{Type/Term}` behind the `univ::` namespace
```

It's important to write down a type-level AST like that for universe levels
so our macro system can actually target it in the computation.

## `zenum`

Inductive types enforced by sealing.

### Syntax

```rust
dtt!{
    zenum List<U: Univ, T: Type<U>>: Type<U> {
        Nil<U, T>,
        Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            => List::AsTrait<U = U, T = T> // Optional, for when we want to make specific constructors like Refl
    }
}
```

Emits:

```rust
pub mod List {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub trait AsTrait: Gate + TypeCheck<AsType<U = Self::U, T = Self::T>> {
            type U: Univ;
            type T: Type<Self::U>;
        }

        pub struct AsType<U: Univ, T: Type<U>>(PhantomData<...>);
        impl<U: Univ, T: Type<U>> crate::Type<U> for AsType<U, T> {}

    }
    pub use formation::{AsTrait, AsType};

    pub mod intro {
        pub trait Intro: Gate {
            type U: Univ;
            type T: Type<Self::U>;
        }
        impl<I: Intro> AsTrait for I 
        where
            I: TypeCheck<AsType<Self::U, Self::V>>
        {
            type U = <I as Intro>::U;
            type T = <I as Intro>::T;
        }
        pub struct Nil<U, T>(PhantomData<...>);
        pub struct Cons<U, T, Head, Tail>(PhantomData<...>);

        impl<U: Univ, T: Type<U>> sealed::Seal for Nil<U, T> {}
        impl<U: Univ, T: Type<U>> Gate for Nil<U, T> {}
        impl<U: Univ, T: Type<U>> Intro for Nil<U, T> {
            type U = U;
            type T = T;
        }
        impl<U: Univ, T: Type<U>> InferType for Nil<U, T> {
            type U = U;
            type Type = AsType<U, T>;
        }

        impl<U: Univ, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            sealed::Seal for Cons<U, T, Head, Tail>
        {}
        impl<U: Univ, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            Gate for Cons<U, T, Head, Tail>
        {}
        impl<U: Univ, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            Intro for Cons<U, T, Head, Tail>
        {
            type U = U;
            type T = T;
        }
        impl<U: Univ, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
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
        {
            type Type: Type<Self::OutU>;
        }

        pub trait PropFamily<P: super::AsTrait>:
            crate::PropFamily<InU = <P as super::AsTrait>::U>
        {
            type Prop: Prop;
        }

        pub trait TypeMotive {
            type Nil<U: Univ, T: Type<U>>: TypeFamily<Nil<U, T>>;
            type Cons<
                U: Univ,
                T: Type<U>,
                Head: TypeCheck<T>,
                Tail: List::AsTrait<U=U, T=T>
                IH_Tail: TypeFamily<Tail>
            >: TypeFamily<Cons<U, T, Head, Tail>>;
        }
        pub trait PropMotive {
            type Nil<U: Univ, T: Type<U>>: PropFamily<Nil<U, T>>;
            type Cons<
                U: Univ,
                T: Type<U>,
                Head: TypeCheck<T>,
                Tail: List::AsTrait<U=U, T=T>
                IH_Tail: PropFamily<Tail>
            >: PropFamily<Cons<U, T, Head, Tail>>;
        }

        struct TypeInd<M: TypeMotive, P: AsTrait>(...);
        struct PropInd<M: PropMotive, P: AsTrait>(...);
    }

    pub use elim::{TypeFamily, Motive, Ind};

    pub mod conv {
        impl<M: TypeMotive, U: Univ, T: Type<U>> TypeFamily<Nil<U, T>> for TypeInd<M, Nil<U, T>> {
            type Type = <M as TypeMotive>::Nil<U, T>;
        }

        impl<M: TypeMotive, U: Univ, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U=U, T=T>>
        TypeFamily<Cons<U, T, Head,Tail>> for TypeInd<M, Cons<U, T, Head, Tail>>
        where
            TypeInd<M, Tail>: TypeFamily<Tail>
        {
            type Type = <M as TypeMotive>::Cons<U, T, Head, Tail, Ind<M, Tail>>;
        }

        impl<M: PropMotive, U: Univ, T: Type<U>> PropFamily<Nil<U, T>> for PropInd<M, Nil<U, T>> {
            type Type = <M as PropMotive>::Nil<U, T>;
        }

        impl<M: PropMotive, U: Univ, T: Type<U>, Head: TypeCheck<T>, Tail: List::AsTrait<U=U, T=T>>
        PropFamily<Cons<U, T, Head,Tail>> for PropInd<M, Cons<U, T, Head, Tail>>
        where
            PropInd<M, Tail>: PropFamily<Tail>
        {
            type Type = <M as PropMotive>::Cons<U, T, Head, Tail, Ind<M, Tail>>;
        }
    }
}
```

Breakdown:

- `mod formation` defines the formation rules for the "type". It defines the two objects that users
  would access in for `List` - `::AsTrait` as a RHS of a `:` constraint and `::AsType` as the LHS of a `:` constraint.
  * `AsType` encodes the `List<U, T>` as a term in the typing judgement that can be used as an argument to type constructors and such.
    for instance, we could use it inside the `List` recursively: `List (List T) : Type 0 := List::AsType<U, List::AsType<U, T>>`.
  * `AsTrait` encodes the `List<U, T>` as a type in the typing judgement. It obviously cannot be used as an argument to type constructors
    as it is a trait. But since one of its args is a type, we can insert a list into the arg:
    ```rust
    // Typing judgement: `my_list : List (List T)`
    MyList: List::AsTrait<U = U, T = List::AsType<U, T>>
    ```
  * It defines a trait `Gate` that cannot be impld by anything except stuff within the `List` module. That makes the `List::AsTrait` sealed
    which naturally acts as a sum type.
  * Notice that `::AsTrait` is a subtrait of `TypeCheck<::AsType<Self::U, Self::T>>`. This means any instance of `::AsTrait` automatically is
    `TypeCheck<::AsType<Self::U, Self::T>>`, which in turn is automatically `InferType<Type=::AsType<Self::U, Self::T>>`.
    But not vice versa, unfortunately. We cannot deduce from 
- `mod intro` defines the introduction rules. Self explanatory - defines `trait Intro`, defines all the introduction rules as instances of `Intro`,
  then blanket implements `AsTrait` for all the stuff that were registered into `Intro` (and cannot be extended because of the `:Gate` supertrait).
- `mod elim` defines 2 x 3 baseline things. For `Sort = Type/Prop`, it defines the following:
  * `trait {Sort}Family<P: AsTrait>` - a baseline trait for type families where `List::AsTrait` is the base space, and not yet resolved
    total space. This is so downstream Pi/Sigma types can subtrait from it and extend it with the total space's shape downstream. More
    on that later. In general, downstream stuff takes the sub-trait of this trait whenever we want a type family where the base space is
    `List::AsTrait`.
  * `trait {Sort}Motive` - a trait that encapsulates all possible motives downstream. This basically encodes the inductive principle at play -
    a valid motive must be able to produce a witness of the total space for every constructor, and if a constructor has recursive children
    then we add the inductive hypothesis to that constructor's handler within the motive. That's where the `IH_Tail` come from -
    the macro detects any recursive items within the ctor and generates within the motive `IH_{Item}` for each recursive item.
    This trait will be used by downstream `match` statements to ensure that the match statement is exhaustive, while the further properties
    of the motive would be handled by something else.
  * `struct {Sort}Ind<M: Motive, P: AsTrait>` computes the inductive recursion for that type given a motive.
    Its impls of `{Sort}Family` given by an arbitrary motive allow us to compute the fibers for the element,
    while the subtraits of `{Sort}Family` that we'd extend and implement a localized `List::{Sort}Ind<LocalMotive, P: List::AsTrait>`
    would serve as the additional properties. More on that later.
  The downstream eliminators rely extensively on those 3 objects to create custom properties.
- `mod conv` - calculates the baseline conversion rules. The fine grained conversion rules, where the `TypeCheck` isn't the only
  thing we're doing for the output, is explained further.

For Prop (for illustration purposes only, the full `Eq` mod as more stuff to it potentially
and is a foundational type):

```rust
dtt!{
    zenum Eq<U: Univ, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>: Prop {
        Refl<U, T, X: TypeCheck<T>> => Eq::AsTrait<U = U, T = T, X = X, Y = X>
    }
}
```

Emits:

```rust
pub mod Eq {
    use crate::{Prop, InferUniv, Sort};
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub trait AsTrait: Gate + PropCheck<AsProp<Self::U, Self::T, Self::X, Self::Y>> {
            type U: Univ;
            type T: Type<Self::U>;
            type X: TypeCheck<Self:;T>;
            type Y: TypeCheck<Self::T>;
        }

        pub struct AsProp<U, T, X, Y>(PhantomData<...>);
        impl<U: Univ, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>
        InferUniv for AsProp<U, T, X, Y> {
            type Univ = L0;
        }
        impl<U: Univ, T: Type<U>, X: TypeCheck<T>, Y: TypeCheck<T>>
        Prop for AsProp<U, T, X, Y> {}

    }
    pub use formation::{AsTrait, AsProp};

    pub mod intro {
        pub trait Intro: Gate {
            type U: Univ;
            type T: Type<Self::U>;
            type X: TypeCheck<Self:;T>;
            type Y: TypeCheck<Self::T>;
        }
        impl<I: Intro> AsTrait for I
        where
            I: TypeCheck<AsProp<Self::U, Self::T, Self::X, Self::Y>>
        {
            type U = <I as Intro>::U;
            type T = <I as Intro>::T;
            type X = <I as Intro>::X;
            type Y = <I as Intro>::Y;
        }
        struct Refl<U: Univ, T: Type<U>, X: TypeCheck<T>>(...);
        impl<U: Univ, T: Type<U>, X: TypeCheck<T>> sealed::Seal for Refl<U, T, X> {}
        impl<U: Univ, T: Type<U>, X: TypeCheck<T>> Gate for Refl<U, T, X> {}
        impl<U: Univ, T: Type<U>, X: TypeCheck<T>> Intro for Refl<U, T, X> {
            type U = U;
            type T = T;
            type X = X;
            type Y = X;
        }
        impl<U: Univ, T: Type<U>, X: TypeCheck<T>> InferProp for Refl<U, T, X> {
            type Prop = AsProp<U, T, X, X>;
        }
    }
    pub use intro::{Refl, Intro};

    pub mod elim {
        pub trait PropFamily<P: super::AsTrait>:
            crate::PropFamily<InU = <P as super::AsTrait>::U>
        {
            type Prop: Prop;
        }

        pub trait PropMotive {
            type Refl<U: Univ, T: Type<U>, X: TypeCheck<U>>: PropFamily<Refl<U, T, X>>;
        }

        pub struct PropInd<M: PropMotive, P: super::AsTrait>(...);
    }
    pub use elim::{TypeFamily, Motive, Ind};
    pub mod conv {
        impl<M: PropMotive, U: Univ, T: Type<U>, X: TypeCheck<U>>
        PropFamily<Refl<U, T, X>> for Ind<M, Refl<U, T, X>>
        {
            type Prop = <M as PropMotive>::Refl<U, T, X>;
        }
    }
}
```

A lot of similarities, with `Type` replaced with `Prop` anywhere necessary.
One caveat is that you'll notice that there's only `PropFamily, PropMotive, PropInd` - that's because we make `Prop` an impredicative
universe and we explicitly forbid Large Elimination.

## `zstruct`

Unlike `zenum` where we have a fixed set of constructors, here the trait serves as an interface
for arbitrary user types to implement and subscribe to it.

### Syntax

```rust
dtt!{
    zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L0> {
        type Container: Container<Value = V>;
        type Generator: GlobalGenerator<E, V = V, Container = Self::Container>;
        const GENERATOR: Self::Generator;
        fn describe() -> String;
        type MethodAsGAT<X: XTrait>: RetType<Self>;
    }
}
```

### Emission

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
        pub trait Interface {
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
        pub trait TypeFamily<P: AsTrait>: dtt::TypeFamily<InU = L1> {
            type Type: Type<Self::OutU>;
        }
        pub trait PropFamily<P: AsTrait>: dtt::PropFamily {
            type Prop: Prop;
        }
    }
    pub use elim::{TypeFamily, PropFamily};

    pub type Entity<D> = <D as AsTrait>::Entity;
    pub type V<D> = <D as AsTrait>::V;
    pub type Container<D> = <D as AsTrait>::Container;
    pub fn describe<D: AsTrait>() -> String {
        <D as AsTrait>::describe()
    }
    pub type MethodAsGAT<D, X> = <D as AsTrait>::MethodAsGAT<X>;
}
```

That means that users may use `impl<...> Schema::Interface for UserType<...> { ... }` as a way
to make their own `Schema` term using `Data<UserType<...>>` if they so wish!

And once someone makes such a `Data<UserType<...>>` wrapped value, they can use the projections

```rust
type MyTypesEntity = Schema::Entity<Data<UserType<...>>>;
```

in their codebase.

Similarly, we can make a `Prop`-universe structures:


```rust
dtt!{
    zenum Nat: Type<0> {
        Zero,
        Succ<N: Nat::AsTrait>
    };
    
    zstruct NonZeroNatural<Number: Nat::AsTrait>: Prop {
        type Pred: Nat::AsTrait;
        // Gets desugared into `Eq::AsTrait<X = Number, Y = Nat::Succ<Self::Pred>>`
        type NonZero: Number = Nat::Succ<Self::Pred>;
    }
}
```

The `zstruct` emits:

```rust
pub mod NonZeroNatural {
    pub mod formation {
        mod sealed { pub trait Seal {} }
        pub trait Gate: sealed::Seal {}

        pub struct AsProp<Number, Pred, NonZero>(PhantomData<...>);
        impl<Number: Nat::AsTrait, Pred: Nat::AsTrait, NonZero: Eq::AsTrait<X = Number, Y = Nat::Succ<Pred>>>
        Prop for AsProp<Number, Pred, NonZero> { }

        pub trait AsTrait: Gate + PropCheck<AsProp<Self::Number, Self::Pred, Self::NonZero>> {
            type Number: Nat::AsTrait;
            type Pred: Nat::AsTrait;
            type NonZero: Eq::AsTrait<X = Self::Number, Y = Nat::Succ<Pred>>;
        }
    }
    pub use formation::{AsProp, AsTrait};

    pub mod intro {
        pub trait Interface {
            type Number: Nat::AsTrait;
            type Pred: Nat::AsTrait;
            type NonZero: Eq::AsTrait<X = Self::Number, Y = Nat::Succ<Pred>>;
        }

        pub struct Exists<I: Interface>(PhantomData<...>);
        impl<I: Interface> sealed::Seal for Exists<I> {}
        impl<I: Interface> Gate for Exists<I> {}              // AsTrait: Gate forces them
        impl<I: Interface> InferProp for Exists<I> {
            type Prop = AsProp<
                I::Number,
                I::Pred,
                I::NonZero
            >;
        }
        impl<I: Interface> AsTrait for Exists<I> {
            type Number = <I as Interface>::Number;
            type Pred = <I as Interface>::Pred;
            type NonZero = <I as Interface>::NonZero;
        }
    }
    pub use intro::{Data, Interface};

    pub mod elim {
        pub trait PropFamily<P: AsTrait>: dtt::PropFamily {
            type Prop: Prop;
        }
    }
    pub use elim::{PropFamily};
}
```

Note - we might want to think what do we do to inforce Large Elimination Guard.
One idea I had is to make `Interface` take all the parameters while `::AsTrait` would
only expose the params that are `Prop` valued for elimination.
Although doing it through the macro is probably impossible. For now we can keep as is
and not worry about it.

Btw, we don't make a `trait {Sort}Motive` for the the `zstruct` simply because there's only
one way to construct it via `Data<I: Interface>/Exists<I: Interface>`.

## The Pi Type

### Syntax

We use `decl zfn` to declare a Pi type, and `zfn` declares

```rust
dtt!{
    decl zfn ListBinOp<
        U: Univ,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    >: List::AsTrait<U = U, T = T>;
}
```

### Universe Levels

We can compute the universe level of this Pi type as so:

1. The first `U: Univ` gets put into the `univ::Max` expression directly as a node
2. `T: Type<U>` is a known pattern that we can just extract the `U` directly from the `: Type<U>`,
    and if there was `:Type<univ::Succ<U, K>>` we'd extract `univ::Succ<U, K>` and also insert as a node into `univ::Max`.
3. `L1: List::AsTrait<U = U, T = T>` the `: List::AsTrait<U = U, T = T>` is recognized as a user (not foundation) `zenum/zstruct`,
    and rather than attempting to extract the trait's args (which isn't possible in a general case),
    we can directly query the term `L1` itself for its own universe level through the type system.
4. `L2: List::AsTrait<U = U, T = T>` - ditto.
5. We combine them together into `univ::Max<...>` fold at macro generation time inside the `mod ListBinOp::formation` module:
    ```rust
    type InU<{The Arguments of the Pi type}> = univ::Max<{Arg1 univ}, univ::Max<{Arg2 univ}, univ::Max<{Arg3 univ}, ...>>>;
    // Example:
    type InU<U, T, L1, L2> = univ::Max<U, univ::Max<univ::OfTerm<L1>, univ::OfTerm<L1>>>;
    ```
6. We then also fill out the same for the output:
    * If we see an `{Ident}::AsTrait<{(Binder = Val),*}>`, we know it was to be matched with our framework,
      so we know that we can compute the universe level by doing `univ::OfType<{Ident}::AsType<{(Val),*}>>`.
      Example:
      ```rust
      : List::AsTrait<U = UofX, T = TofX> --> List::AsType<UofX, TofX>
      ```
    * If we see `: TypeCheck<SomeT<...>>`, we know the inner type can be shoved into `univ::OfType<SomeT<...>>`
    * If we see a `: Expr1 = Expr2`, this gets desugared into `Eq::AsTrait<U = univ::OfTerm<Expr1>, T = TypeOf<Expr1>, Expr1, Expr2>`
      which means its output universe is `LProp`.
    * Anything else we don't really permit.

Note - in any stage if we detect duplicates of any universe level on the argument universe denotations, we simply dedup them
because `univ::Max` would do so anyway. Such was the case with the `ListBinOp`:

```rust
    ListBinOp<
        U: Univ,                          // --> U
        T: Type<U>,                       // --> U
        L1: List::AsTrait<U = U, T = T>,  // --> univ::OfTerm<L1>
        L2: List::AsTrait<U = U, T = T>   // --> univ::OfTerm<L2>
    >: List::AsTrait<U = U, T = T>;       // --> univ::OfType<List::AsType<U, T>>
```

gets mapped into
```rust
// InURaw := univ::Max<*(U, U, univ::OfTerm<L1>, univ::OfTerm<L2>)>
// InU := Normalize(InURaw) = univ::Max<*(U, univ::OfTerm<L1>, univ::OfTerm<L2>)>
type InU<U, T, L1, L2> = univ::Max<U, univ::Max<univ::OfTerm<L1>, univ::OfTerm<L2>>>;

// OutURaw := univ::OfType<List::AsType<U, T>>
// OutU := Normalize(OutURaw) = OutURaw
type OutU<U, T, L1, L2> = univ::OfType<List::AsType<U, T>>;
```

This happens at macro time syntactically; then gets translated into `univ::Max<..., univ::Max<..., ...>>`
and the type/trait system does the rest for us.

Open question:

- Since we emit `::AsTrait, ::AsType<...>` for every `zenum, ztruct` and also `Pi/Sigma`, what is the type
  we assign to `::AsType`? `List::AsType<U, T>` is a struct, and hence can be used
  as a LHS of a typing judgement -> it's the type as a **term**. as such, its own type should be `Type<univ::Succ<U>>`?

### Emission

Assuming we solved the universe situation:

```rust
pub mod ListBinOp {
    pub trait Domain {
        type U: Univ;
        type T: Type<Self::U>;
        type L1: List::AsTrait<U = Self::U, T = Self::T>;
        type L2: List::AsTrait<U = Self::U, T = Self::T>;
    }
    pub mod formation {
        pub struct AsType;
        // Calculate the unvierse levels:
        pub type InU<U, T, L1, L2> = univ::Max<U, univ::Max<univ::OfTerm<L1>, univ::OfTerm<L1>>>;
        pub type OutU<U, T, L1, L2> = univ::OfType<List::AsType<U, T>>;
        pub type TotalU<U, T, L1, L2> = univ::Max<InU<U, T, L1, L2>, OutU<U, T, L1, L2>>;

        // TODO: Something is wrong here! We need to discuss this!
        // impl<Input: Domain> InferUniv for AsType {
        //     type Univ = TotalU<Input::U, Input::T, Input::L1, Input::L2>;
        // }

        pub trait AsTrait: TypeCheck<AsType> {
            type Compute<Input: Domain>: List::AsTrait<U = Input::U, T = Input::T>;
        }
    }

    pub mod intro {
        pub trait Interface {
            type Compute<Input: Domain>: List::AsTrait<U = Input::U, T = Input::T>;
        }

        pub struct Lambda<I: Interface>(PhantomData<I>);

        impl<I: Interface> InferType for Lambda<I> {
            type Univ = <I as Interface>::U;
            type Type = formation::AsType;
        }
        impl<I: Interface> formation::AsTrait for Lambda<I> {
            type Compute<Input: Domain> = <I as Interface>::Compute<Input>;
        }
    }
    pub mod elim {
        pub trait TypeFamily<F: AsTrait>: crate::TypeFamily<InU=???> { }

        pub struct Eval<F: AsTrait, Input: Domain>(...);

        impl<F: AsTrait, Input: Domain> TypeFamily<F> for Eval<F, Input> { }
    }
}

```

This needs some work. And this is why I come to you.

