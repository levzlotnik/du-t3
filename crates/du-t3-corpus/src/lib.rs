//! `du-t3-corpus` — validated end-to-end surface corpus for `du_t3::program!`.
//!
//! Split across two independent `du_t3::program!` blocks to prove lowering is
//! purely syntactic and local (clause-functions never consult domain ASTs;
//! name resolution rides `use super::*;` chains and `du_t3::prelude::*`).
//!
//! This crate depends on the `du-t3` facade alone and carries no crate-level
//! `#![allow(...)]`: `du_t3::setup!();` imports the kernel prelude, and every
//! emitted module brings its own lint allowances.

du_t3::setup!();

du_t3::program! {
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

    /// Length-indexed vectors (ATB-indexed GADT).
    zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
            => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
    }

    /// Bounded natural numbers `0 .. N` (zero-parameter ATB-indexed GADT).
    zenum Fin: <N: Nat::AsTrait> -> Type {
        FZero<K: Nat::AsTrait> => Fin::AsTrait<N = Nat::Succ<K>>,
        FSucc<I: Fin::AsTrait<N = K>> => Fin::AsTrait<N = Nat::Succ<K>>,
    }

    /// Propositional equality (multi-index ATB-indexed GADT).
    zenum Eq<T: Type>: <A: TypeCheck<T>, B: TypeCheck<T>> -> Type {
        Refl<T, X: TypeCheck<T>> => Eq::AsTrait<T, A = X, B = X>,
    }

    /// Typed expression GADT indexed by `: Type`.
    zenum Expr: <T: Type> -> Type {
        LitNat<N: Nat::AsTrait> => Expr::AsTrait<T = Nat::AsType>,
        LitMode<M: Mode::AsTrait> => Expr::AsTrait<T = Mode::AsType>,
        AddExpr<L: Expr::AsTrait<T = Nat::AsType>, R: Expr::AsTrait<T = Nat::AsType>>
            => Expr::AsTrait<T = Nat::AsType>,
    }
}

du_t3::program! {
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

    /// Construct a `Pair` from two terms.
    zfn MakePair<T1: Type, T2: Type, A: TypeCheck<T1>, B: TypeCheck<T2>>: Pair::AsTrait<T1, T2> {
        Pair::AsTrait<T1, T2> {
            type Fst = A;
            type Snd = B;
        }
    }

    /// Double every element of a `Vec<Nat; N>`, preserving length `V::N`.
    zfn VecDoubleAll<V: Vec::AsTrait<Nat::AsType>>: Vec::AsTrait<Nat::AsType, N = V::N> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<Nat::AsType, N: Nat::AsTrait = V::N> {
            VNil<Nat::AsType> => VNil<Nat::AsType>,
            VCons<Nat::AsType, Head: Nat::AsTrait, Tail: Vec::AsTrait<Nat::AsType>> =>
                VCons<Nat::AsType, Double::Call<Head>, VecDoubleAll::Call<Tail>>,
        }
    }

    /// Sum all elements of a `Vec<Nat; N>`.
    zfn VecSum<V: Vec::AsTrait<Nat::AsType>>: Nat::AsTrait {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<Nat::AsType, N: Nat::AsTrait = V::N> {
            VNil<Nat::AsType> => Nat::Zero,
            VCons<Nat::AsType, Head: Nat::AsTrait, Tail: Vec::AsTrait<Nat::AsType>> =>
                Add::Call<Head, VecSum::Call<Tail>>,
        }
    }

    /// Length-preserving vector concatenation (`N = Add<V1::N, V2::N>`).
    zfn VecAppend<T: Type, V1: Vec::AsTrait<T>, V2: Vec::AsTrait<T>>:
        Vec::AsTrait<T, N = Add::Call<V1::N, V2::N>>
    {
        use super::Vec::intro::*;
        match V1 as Vec::AsTrait<T, N: Nat::AsTrait = V1::N> {
            VNil<T> => V2,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                VCons<T, Head, VecAppend::Call<T, Tail, V2>>,
        }
    }

    /// Chained vector concatenation (`N = Add<Add<V1::N, V2::N>, V3::N>`).
    zfn DoubleVecAppend<
        T: Type,
        V1: Vec::AsTrait<T>,
        V2: Vec::AsTrait<T>,
        V3: Vec::AsTrait<T>,
    >: Vec::AsTrait<T, N = Add::Call<Add::Call<V1::N, V2::N>, V3::N>> {
        VecAppend::Call<T, VecAppend::Call<T, V1, V2>, V3>
    }

    /// Large-eliminating discriminator (`Zero => P`, `Succ<_> => Unit::AsType`)
    /// for constructive `noConfusion`.
    zfn IfSuccOr<P: Type, M: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => P,
            Succ<K: Nat::AsTrait> => Unit::AsType,
        }
    }

    /// Exhaustive helper for total `VecHead` via constructive `IfSuccOr`.
    zfn VecHeadHelper<
        T: Type,
        V: Vec::AsTrait<T>,
        H: TypeCheck<IfSuccOr::Call<T, V::N>>,
    >: TypeCheck<T> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => H,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Head,
        }
    }

    /// Total head of a non-empty vector `Vec<T; Succ<K>>`.
    zfn VecHead<T: Type, K: Nat::AsTrait, V: Vec::AsTrait<T, N = Nat::Succ<K>>>: TypeCheck<T> {
        VecHeadHelper::Call<T, V, Unit::Tt>
    }

    /// Predecessor on `Nat`: `Zero => Zero`, `Succ<K> => K`.
    zfn Pred<M: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => K,
        }
    }

    /// Exhaustive helper for `VecTail` (`N = Pred<V::N>`).
    zfn VecTailHelper<T: Type, V: Vec::AsTrait<T>>: Vec::AsTrait<T, N = Pred::Call<V::N>> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => VNil<T>,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Tail,
        }
    }

    /// Total tail of a non-empty vector `Vec<T; Succ<K>>` returning `Vec<T; K>`.
    zfn VecTail<T: Type, K: Nat::AsTrait, V: Vec::AsTrait<T, N = Nat::Succ<K>>>:
        Vec::AsTrait<T, N = K>
    {
        VecTailHelper::Call<T, V>
    }

    /// Length-preserving zip of two same-length vectors.
    zfn VecZip<
        T1: Type,
        T2: Type,
        V1: Vec::AsTrait<T1>,
        V2: Vec::AsTrait<T2, N = V1::N>,
    >: Vec::AsTrait<Pair::AsType<T1, T2>, N = V1::N> {
        use super::Vec::intro::*;
        match V1 as Vec::AsTrait<T1, N: Nat::AsTrait = V1::N> {
            VNil<T1> => VNil<Pair::AsType<T1, T2>>,
            VCons<T1, H1: TypeCheck<T1>, T1s: Vec::AsTrait<T1>> => VCons<
                Pair::AsType<T1, T2>,
                MakePair::Call<T1, T2, H1, VecHead::Call<T2, T1s::N, V2>>,
                VecZip::Call<T1, T2, T1s, VecTail::Call<T2, T1s::N, V2>>,
            >,
        }
    }

    /// Symmetry of propositional equality `Eq<T; A, B> -> Eq<T; B, A>`.
    zfn EqSym<T: Type, P: Eq::AsTrait<T>>: Eq::AsTrait<T, A = P::B, B = P::A> {
        use super::Eq::intro::*;
        match P as Eq::AsTrait<T, A: TypeCheck<T> = P::A, B: TypeCheck<T> = P::B> {
            Refl<T, X: TypeCheck<T>> => Refl<T, X>,
        }
    }

    /// Transitivity of propositional equality `Eq<T; A, B> -> Eq<T; B, C> -> Eq<T; A, C>`.
    zfn EqTrans<
        T: Type,
        P1: Eq::AsTrait<T>,
        P2: Eq::AsTrait<T, A = P1::B>,
    >: Eq::AsTrait<T, A = P1::A, B = P2::B> {
        use super::Eq::intro::*;
        match P1 as Eq::AsTrait<T, A: TypeCheck<T> = P1::A, B: TypeCheck<T> = P1::B> {
            Refl<T, X: TypeCheck<T>> => P2,
        }
    }

    /// Large-eliminating discriminator (`Zero => Unit::AsType`, `Succ<_> => P`).
    zfn IfZeroOr<P: Type, M: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => Unit::AsType,
            Succ<K: Nat::AsTrait> => P,
        }
    }

    /// Ex falso quodlibet via kernel `Void::Absurd`.
    zfn FromVoid<T: Type, V: Void::AsTrait>: TypeCheck<T> {
        Void::Absurd<T, V>
    }
}
