# Some thoughts

I've taken a few days to think about what to do about the Pi type (and Sigma type as well, though it is easier)
and I have arrived at certain insights.

## Pi Type Universe Resolution

We've been oscillating between

(a) "save the universe arg from the telescope itself into the `::AsTrait` as a field, and keep `::Compute<Input: Domain>` as a GAT"
(b) "put the entire `Input: Domain` as a generic arg, and `Compute` is just the associated type dependent on `Input`"

E.g:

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

In (a), we'd only put `type AsTrait::U` into the the associated types of 
```rust
trait ListBinOp::AsTrait { 
    type U: Univ;
    type Compute<Input: Domain>: List::AsTrait<U = U, T = Input::T>;
}
```

and we'd "miss" on the rest of the universe levels within `ListBinOp::Domain`;

In (b), we'd put the domain as a generic arg:

```rust
trait ListBinOp::AsTrait<Input: Domain> {
    type Out: List::AsTrait<U = Input::U, T = Input::T>;
}
```

**I propose:**

```rust
mod ListBinOp {
    pub mod formation {
        // The macro parses the argument's type patterns:
        // (<something>: Univ | <something>: Type<Something>) --> associated type in trait
        // else                                               --> folded into the `type Compute<{Args}>` GAT args
        pub trait AsTrait: Gate + TypeCheck<AsType<Self::U, Self::T>> {
            type U: Univ;
            type T: Type<U>;

            // Notice we got rid of `trait Domain`! We carry the args directly inside the `type Compute<...>` GAT
            type Compute<
                L1: List::AsTrait<U = Self::U, T = Self::T>,
                L2: List::AsTrait<U = Self::U, T = Self::T>
            >: List::AsTrait<U = Self::U, T = Self::T>;
        }

        // The macro parses the argument's type patterns:
        // <something>: Univ                                                  --> <something>
        // <something>: Type<Something>                                       --> Something
        // <something>: Something::AsTrait<Arg1 = Val1, Arg2 = Val2, ...>     --> univ::OfType<Something::AsType<Val1, Val2, ...>>
        // anything else                                                      --> skip
        // After parsing, it accumulates all the args into a list and dedupes the expressions that would be identical,
        // then folds the list into the appropriate `univ::Max, univ::Succ` tree expression
        pub type InU<U: Univ, T: Type<U>> =
            univ::Max<
                // From the macro's args: [U: Univ, T: Type<U>]
                U,
                // From the macro's args: [L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>]
                univ::OfType<List::AsType<U, T>>
            >;

        // Same generic args as `Domain`
        pub struct AsType<U: Univ, T: Type<U>>(...);
        impl<U: Univ, T: Type<U>> InferUniv for AsType<U, T> { type Univ = InU<U, T>; }
        impl<U: Univ, T: Type<U>> Type<InU<U, T>> for AsType<U, T> {}
    }
}
```

That way we cleanly separate the universe related args from concrete args, which also cleanly cascades
into the `Interface` trait and especially for the `Lambda` constructor:

```rust
pub mod intro {
    pub trait Interface {
        type U: Univ;
        type T: Type<U>;

        type Compute<
            L1: List::AsTrait<U = Self::U, T = Self::T>,
            L2: List::AsTrait<U = Self::U, T = Self::T>
        >: List::AsTrait<U = Self::U, T = Self::T>;
    }

    pub struct Lambda<I: Interface>(...);

    impl<I: Interface> InferType for Lambda<I: Interface> { type Type = formation::AsType<I::U, I::T>; }

    impl<I: Interface> formation::AsTrait for Lambda<I: Interface> {
        type U = <I as Interface>::U;
        type T = <I as Interface>::T;

        type Compute<
            L1: List::AsTrait<U = Self::U, T = Self::T>,
            L2: List::AsTrait<U = Self::U, T = Self::T>
        > = <I as Interface>::Compute<L1, L2>;
    }
}
```

Then we have `elim` and `conv` that eliminate by the domain directly:

```rust
pub mod elim {
    // Baseline trait for all type families that take the Pi term as an input
    pub trait TypeFamily<F: formation::AsTrait>: crate::TypeFamily<InU = ...> {
        type Out: List::AsTrait<U = F::U, T = F::T>;
    }

    pub struct Beta<F: formation::AsTrait, Input: Domain<F::U, F::T>>(...)

}

pub mod conv {
    impl<F: formation::AsTrait, Input: Domain<F::U, F::T>> TypeFamily<F> for Beta<F, Input> {
        type Out = <F as formation::AsTrait>::Compute<Input>;
    }
}
```

## `Forall` vs `Pi`

`Forall` would be similar to `Pi` but impredicative - we replace all the
`AsType -> AsProp, TypeFamily<F: AsTrait> -> PropFamily<F: AsTrait>`, etc.

## Inductive Type's Motives Mechanics and Match Statements

Consider the following desired way we'd want to express a function item:

```rust
dtt!{
    // Monomorphic for univ 0
    [ListBinOp::AsTrait<U = univ::L0, T = Nat::AsType>]
    zfn ConcatNat<
        L1: List::AsTrait<U = univ::L0, T = Nat::AsType>,
        L2: List::AsTrait<U = univ::L0, T = Nat::AsType>
    >: List::AsTrait<U = univ::L0, T = Nat::AsType> {
        match L1 as List::AsTrait<U = univ::L0, T = Nat::AsType> {
            Nil<univ::L0, Nat::AsType> => L2,
            Cons<univ::L0, Nat::AsType, Head: TypeCheck<Nat::AsType>, Tail: List::AsTrait<univ::L0 = univ::L0, T = Nat::AsType>> =>
                Cons<univ::L0, Nat::AsType, Head, ConcatPoly::Apply<univ::L0, Nat::AsType, Tail, L2>>
        }
    }
    // Universe polymorphic:
    [ListBinOp::AsTrait<U = U, T = T>]
    zfn ConcatPoly<
        U: Univ,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    >: List::AsTrait<U = U, T = T> {
        match L1 as List::AsTrait<U = U, T = T> {
            Nil<U, T> => L2,
            Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                Cons<U, T, Head, ConcatPoly::Apply<U, T, Tail, L2>>
        }
    }
}
```

Let's do the universe polymorphic one since it's easier to type and there's no loss of generality:

```rust
pub mod ConcatPoly {
    use ListBinOp::Domain;
    pub struct Fn<U: Univ, T: Type<U>>(...);

    pub mod compute {
        // Here we make our recursive computations!
        pub mod match_L1 {
            // 1. Define the captured variables we're passing into the branches:
            pub struct Capture<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>(...);
            // 2. Define the local eliminator type family as a subtrait of the matched input's elimination type family
            pub trait TypeFamily<U: Univ, T: Type<U>, L1: List::AsTrait<U=U, T=T>>: List::elim::TypeFamily<L1, Type=List::AsType<U, T>> {
                type Out: List::AsTrait<U = U, T = T>;
            }
            // 3. Define the local motive term and impl the motive trait for it
            pub struct CapMotive<C>(...);
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
            List::elim::Motive for CapMotive<Capture<U, T, L2>> {
                type U = U;
                type T = T;
                type Nil = Arm__Nil<Capture<U, T, L2>>;
                type Cons<
                    Head: TypeCheck<Self::T>,
                    Tail: List::AsTrait<U = U, T = T>,
                    IH_Tail: List::elim::TypeFamily<Tail>
                > = Arm__Cons<Capture<U, T, L2>, Head, Tail>;
            }
            // Define the arms of the match:
            // For each arm we do the following:
            // a. pub struct Arm__{Ctor}<Cap>
            pub struct Arm__Nil<Cap>(...);
            // b. impl<{Capture Args}, {Ctor Args}>
            //    {MatchInputT}::elim::TypeFamily<{Ctor}<{Ctor Args}>> for Arm__{Ctor}<Capture<{Capture Args}>, {Ctor Args}>
            // and
            //    TypeFamily<..., {Ctor}> for Arm__{Ctor}<Capture<{Capture Args}>, {Ctor Args}>
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
            List::elim::TypeFamily<Nil<U, T>> for Arm__Nil<Capture<U, T, L2>> {
                type Type = List::AsType<U, T>;
            }
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
            TypeFamily<U, T, Nil<U, T>> for Arm__Nil<Capture<U, T, L2>> {
                // THIS IS WHERE WE INSERT THE VALUE FROM THE `=>` RHS
                type Out = L2;
            }
            // c. Forward `{MatchInputT}::elim::TypeInd`'s impl of local `TypeFamily` to the arm:
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
            TypeFamily<U, T, Nil<U, T>> for List::elim::TypeInd<CapMotive<Capture<U, T, L2>>, Nil<U, T>> {
                type Out = <Arm__Nil<Capture<U, T, L2>> as TypeFamily<U, T, Nil<U, T>>>::Out;
            }

            // a.
            pub struct Arm__Cons<Cap, Head, Tail>(...);
            // b.
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>, Head, Tail>
            List::elim::TypeFamily<Nil<U, T>> for Arm__Cons<Capture<U, T, L2>, Head, Tail> {
                type Type = List::AsType<U, T>;
            }
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            TypeFamily<U, T, Cons<U, T, Head, Tail>>
            for Arm__Cons<Capture<U, T, L2>, Head, Tail>
            where
                // INDUCTIVE HYPOTHESIS
                List::elim::TypeInd<CapMotive<Capture<U, T, L2>, Tail>: TypeFamily<U, T, Tail>
            {
                // THIS IS WHERE WE INSERT THE VALUE FROM THE `=>` RHS
                type Out = Cons<
                    U, T, Head,
                    // RECURSIVE CALL! In place of `{Self}::Apply<Tail>`!
                    <
                        List::elim::TypeInd<CapMotive<Capture<U, T, L2>>, Tail>
                        as TypeFamily<U, T, Tail>
                    >::Out;
                >;
            }
            // c.
            impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>
            TypeFamily<U, T, Cons<U, T, Head, Tail>>
            for List::elim::TypeInd<CapMotive<Capture<U, T, L2>>, Cons<U, T, Head, Tail>> 
            where
                // INDUCTIVE HYPOTHESIS
                List::elim::TypeInd<CapMotive<Capture<U, T, L2>, Tail>: TypeFamily<U, T, Tail>
            {
                type Out = <
                    Arm__Cons<Capture<U, T, L2>, Head, Tail> as
                    TypeFamily<U, T, Cons<U, T, Head, Tail>>
                >::Out;
            }

            type Compute<
                U: Univ,
                T: Type<U>,
                L1: List::AsTrait<U = U, T = T>,
                L2: List::AsTrait<U = U, T = T>
            > = <
                List::elim::TypeInd<
                    CapMotive<Capture<U, T, L2>>,
                    L1
                > as TypeFamily<U, T, L1>
            >::Out;
        }
    }

    // Target impl:
    impl<U: Univ, T: Type<U>> ListBinOp::Interface for Fn<U, T> {
        type U = U;
        type T = T;

        type Compute<
            L1: List::AsTrait<U = Self::U, T = Self::T>,
            L2: List::AsTrait<U = Self::U, T = Self::T>
        > = match_L1::Compute<U, T, L1, L2>;
    }

    type Apply<U, T, L1, L2> = <Fn<U, T> as ListBinOp::AsTrait>::Compute<L1, L2>;
}

```

By introducing the `mod match_{MatchedVar}` and `struct Capture<...>` inside of it we can keep nesting match statements
as many times as possible by nesting modules inside one another!
we can have

```rust
match L1 as List::AsTrait<...> {
    Nil<...> => L2,
    Cons<..., Head: TypeCheck<...>, Tail: List::AsTrait<...>> =>
        match L2 as List::AsTrait<...> {
            Nil<...> => Cons<..., Head, Nil<...>>,
            Cons<..., SecondHead: TypeCheck<...>, SecondTail: List::AsTrait<...>> =>
                Cons<..., Head, Concat::Apply<..., Tail, Cons<SecondHead, SecondTail>>>
        }
}

```

As an exercise for you, why don't you infer how it would look like from a module structure perspective?
No need to write down full impls, just write down which modules would exist inside the `mod Concat`
and which traits, structs and trait impls appear there?

