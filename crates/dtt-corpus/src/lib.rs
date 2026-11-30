//! `dtt-corpus` — validated end-to-end surface corpus for `dtt` + `dtt-macros`.
//!
//! Split across two independent `dtt!` blocks to prove lowering is purely
//! syntactic and local (clause-functions never consult domain ASTs; name
//! resolution rides `use super::*;` chains and `dtt::prelude::*`).

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_macros::dtt;

dtt! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    /// Polymorphic cons-lists.
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
    }

    /// Polymorphic binary trees (multi-recursive).
    zenum Tree<T: Type> {
        Leaf<T, Val: TypeCheck<T>>,
        Node<T, Left: Tree::AsTrait<T>, Right: Tree::AsTrait<T>>,
    }

    /// Simple enum tag for runtime-bridged record tests.
    zenum Mode {
        Fast,
        Safe,
    }

    /// Polymorphic dependent pair record.
    zstruct Pair<T1: Type, T2: Type> {
        type Fst: TypeCheck<T1>;
        type Snd: TypeCheck<T2>;
    }

    /// Record mixing a type-level tag with runtime `const` and `fn` items.
    zstruct Config {
        type Tag: Mode::AsTrait;
        const MAX_RETRIES: usize;
        fn label() -> &'static str;
    }

    /// Polymorphic binary list operation signature.
    decl zfn ListBinOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T>;

    /// Unary natural-number operation signature.
    decl zfn NatOp<N: Nat::AsTrait>: Nat::AsTrait;
}

dtt! {
    /// Double a natural number (first-class `NatOp`).
    zfn as NatOp Double<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Succ<Succ<Double::Call<K>>>,
        }
    }

    /// Increment a natural number (first-class `NatOp`, direct expression).
    zfn as NatOp Inc<N: Nat::AsTrait>: Nat::AsTrait {
        Nat::Succ<N>
    }

    /// Quadruple via nested direct calls.
    zfn Quadruple<N: Nat::AsTrait>: Nat::AsTrait {
        Double::Call<Double::Call<N>>
    }

    /// Addition on natural numbers.
    zfn Add<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match A as Nat::AsTrait {
            Zero => B,
            Succ<K: Nat::AsTrait> => Succ<Add::Call<K, B>>,
        }
    }

    /// Multiplication via `Add`.
    zfn Mul<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match A as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Add::Call<B, Mul::Call<K, B>>,
        }
    }

    /// `ComputeBlock` `let`-telescope chaining `Add` and `Double`.
    zfn AddThenDouble<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait {
        {
            let Sum: Nat::AsTrait = Add::Call<A, B>;
            Double::Call<Sum>
        }
    }

    /// Double every element of a `List<Nat>`.
    zfn DoubleAll<L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, Double::Call<Head>, DoubleAll::Call<Tail>>,
        }
    }

    /// Polymorphic list concatenation (first-class `ListBinOp`).
    zfn as ListBinOp Concat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                Cons<T, Head, Concat::Call<T, Tail, L2>>,
        }
    }

    /// Nested polymorphic `Concat`.
    zfn DoubleConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>, L3: List::AsTrait<T>>: List::AsTrait<T> {
        Concat::Call<T, Concat::Call<T, L1, L2>, L3>
    }

    /// Polymorphic second-projection (direct expression `ListBinOp`).
    zfn as ListBinOp Second<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        L2
    }

    /// Nested match inside `zfn as Sig`: returns `L2` if `L1` is empty,
    /// otherwise checks `L2` and returns `L1` if `L2` is empty, else concats.
    zfn as ListBinOp SmartConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> => match L2 as List::AsTrait<T> {
                Nil<T> => Cons<T, Head, Tail>,
                Cons<T, H2: TypeCheck<T>, T2: List::AsTrait<T>> =>
                    Cons<T, Head, Concat::Call<T, Tail, Cons<T, H2, T2>>>,
            },
        }
    }

    /// Multi-recursive binary tree mirror.
    zfn MirrorTree<T: Type, Tr: Tree::AsTrait<T>>: Tree::AsTrait<T> {
        use Tree::intro::*;
        match Tr as Tree::AsTrait<T> {
            Leaf<T, Val: TypeCheck<T>> => Leaf<T, Val>,
            Node<T, Left: Tree::AsTrait<T>, Right: Tree::AsTrait<T>> =>
                Node<T, MirrorTree::Call<T, Right>, MirrorTree::Call<T, Left>>,
        }
    }

    /// Swap a `Pair` using top-level projections and a struct literal.
    zfn Swap<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
        Pair::AsTrait<T2, T1> {
            type Fst = Pair::Snd<T1, T2, P>;
            type Snd = Pair::Fst<T1, T2, P>;
        }
    }

    /// Swap a `Pair` by pattern matching on `Pair::Data`.
    zfn SwapMatch<T1: Type, T2: Type, P: Pair::AsTrait<T1, T2>>: Pair::AsTrait<T2, T1> {
        match P as Pair::AsTrait<T1, T2> {
            Pair::Data<T1, T2, I: Pair::Interface<T1, T2>> => Pair::AsTrait<T2, T1> {
                type Fst = <I as Pair::Interface<T1, T2>>::Snd;
                type Snd = <I as Pair::Interface<T1, T2>>::Fst;
            },
        }
    }

    /// Construct a `Config` record with type-level tag and runtime `const`/`fn`.
    zfn MakeConfig<M: Mode::AsTrait>: Config::AsTrait {
        use Mode::intro::*;
        match M as Mode::AsTrait {
            Fast => Config::AsTrait {
                type Tag = Fast;
                const MAX_RETRIES: usize = 0;
                fn label() -> &'static str { "fast" }
            },
            Safe => Config::AsTrait {
                type Tag = Safe;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "safe" }
            },
        }
    }

    /// Higher-order `ListBinOp` application.
    zfn ApplyOp<T: Type, F: ListBinOp::AsTrait<T>, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        ListBinOp::Apply<T, F, L1, L2>
    }

    /// Nested higher-order `ListBinOp` application.
    zfn ApplyTwice<T: Type, F: ListBinOp::AsTrait<T>, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        ListBinOp::Apply<T, F, ListBinOp::Apply<T, F, L1, L2>, L2>
    }

    /// Recursive higher-order map over `List<Nat>`.
    zfn MapNat<F: NatOp::AsTrait, L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, NatOp::Apply<F, Head>, MapNat::Call<F, Tail>>,
        }
    }

    /// Match whose scrutinee is a call expression (`Double::Call<N>`).
    zfn IsDoubleZero<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        match Double::Call<N> as Nat::AsTrait {
            Zero => Mode::Fast,
            Succ<K: Nat::AsTrait> => Mode::Safe,
        }
    }

    /// Match whose scrutinee is a `zstruct` projection of a call expression.
    zfn InvertConfigMode<C: Config::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        match Config::Tag<C> as Mode::AsTrait {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
