//! Clause-functions over the core domains, higher-order attachments, indexed
//! `Vec`/`Fin`/`Eq`/`Expr` operations, and dependent codomain signatures.

du_t3::setup!();
use crate::*;
use crate::Expr;

du_t3::program! {
    /// Attach associated `Nat::Next` to `NatOp`.
    impl<N: Nat::AsTrait> Nat::Next<N> as NatOp(N);

    /// Double a natural number (attached to `NatOp` and `TFn`).
    zfn Double<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N as Nat::AsTrait {
            Zero => Zero,
            Succ<K: Nat::AsTrait> => Succ<Succ<Double::Call<K>>>,
        }
    }
    impl<N: Nat::AsTrait> Double<N> as NatOp(N);
    impl<X: TypeCheck<Nat::AsType>> Double<X> as du_t3::std::TFn<A = Nat::AsType, B = Nat::AsType>(X)
    where
        X: Nat::AsTrait;

    /// Increment a natural number (direct expression, attached to `NatOp`).
    zfn Inc<N: Nat::AsTrait>: Nat::AsTrait {
        Nat::Succ<N>
    }
    impl<N: Nat::AsTrait> Inc<N> as NatOp(N);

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

    /// Polymorphic list concatenation (attached to `ListBinOp`).
    zfn Concat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Nil<T> => L2,
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                Cons<T, Head, Concat::Call<T, Tail, L2>>,
        }
    }
    impl<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>
        Concat<T, L1, L2> as ListBinOp<T = T>(L1, L2);

    /// Nested polymorphic `Concat`.
    zfn DoubleConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>, L3: List::AsTrait<T>>: List::AsTrait<T> {
        Concat::Call<T, Concat::Call<T, L1, L2>, L3>
    }

    /// Polymorphic second-projection (direct expression, attached to `ListBinOp`).
    zfn Second<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        L2
    }
    impl<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>
        Second<T, L1, L2> as ListBinOp<T = T>(L1, L2);

    /// Nested match attached to `ListBinOp`: returns `L2` if `L1` is empty,
    /// otherwise checks `L2` and returns `L1` if `L2` is empty, else concats.
    zfn SmartConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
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
    impl<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>
        SmartConcat<T, L1, L2> as ListBinOp<T = T>(L1, L2);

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
        ListBinOp::Call<T, F, L1, L2>
    }

    /// Nested higher-order `ListBinOp` application.
    zfn ApplyTwice<T: Type, F: ListBinOp::AsTrait<T>, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        ListBinOp::Call<T, F, ListBinOp::Call<T, F, L1, L2>, L2>
    }

    /// Recursive higher-order map over `List<Nat>`.
    zfn MapNat<F: NatOp::AsTrait, L: List::AsTrait<Nat::AsType>>: List::AsTrait<Nat::AsType> {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Cons<Nat::AsType, NatOp::Call<F, Head>, MapNat::Call<F, Tail>>,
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

    /// The `FSucc` layers of a bounded index: a match on an indexed GADT
    /// whose constructor field is bounded by another domain's `AsTrait`
    /// (`FZero<K: Nat::AsTrait>`), restated verbatim in the witness.
    zfn FinDepth<I: Fin::AsTrait>: Nat::AsTrait {
        use super::Fin::intro::*;
        match I as Fin::AsTrait<N: Nat::AsTrait = I::N> {
            FZero<K: Nat::AsTrait> => Nat::Zero,
            FSucc<Prev: Fin::AsTrait> => Nat::Succ<FinDepth::Call<Prev>>,
        }
    }

    /// The tag of a typed expression: a match on an index-`Type` GADT with
    /// fields bounded by `Nat::AsTrait` and `Mode::AsTrait`, and recursive
    /// fields at a concrete index.
    zfn ExprTag<E: Expr::AsTrait>: Mode::AsTrait {
        use super::Expr::intro::*;
        match E as Expr::AsTrait<T: Type = E::T> {
            LitNat<N: Nat::AsTrait> => Mode::Fast,
            LitMode<M: Mode::AsTrait> => M,
            AddExpr<L: Expr::AsTrait<T = Nat::AsType>, R: Expr::AsTrait<T = Nat::AsType>> =>
                ExprTag::Call<L>,
        }
    }

    /// Boxes a `Pair<Nat, List<Nat>>` through an inline struct literal whose
    /// type arguments are spelled out inside the constructor arguments.
    zfn BoxPair<X: TypeCheck<Nat::AsType>, L: List::AsTrait<Nat::AsType>>:
        Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>
    {
        Boxed::Full<
            Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
            Pair::AsTrait<Nat::AsType, List::AsType<Nat::AsType>> {
                type Fst = X;
                type Snd = L;
            },
        >
    }

    /// The first component of a boxed `Pair<Nat, List<Nat>>`, matching the
    /// box and narrowing its payload to the pair's point judgement.
    zfn BoxedFst<B: Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>>:
        TypeCheck<Nat::AsType>
    {
        match B as Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> {
            Boxed::Full<
                Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
                C: Pair::AsTrait<Nat::AsType, List::AsType<Nat::AsType>>
            > => Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, C>,
            Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> => Nat::Zero,
        }
    }

    /// The second component of a boxed `Pair<Nat, List<Nat>>`. A polymorphic
    /// `zstruct` projection only guarantees `TypeCheck<T>` for its field, so
    /// the result is typed with the checking judgement rather than the point
    /// judgement of `List`.
    zfn BoxedSnd<B: Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>>:
        TypeCheck<List::AsType<Nat::AsType>>
    {
        match B as Boxed::AsTrait<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> {
            Boxed::Full<
                Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
                C: Pair::AsTrait<Nat::AsType, List::AsType<Nat::AsType>>
            > => Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, C>,
            Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> => List::Nil<Nat::AsType>,
        }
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
        Vec::VTail::Call<T, K, V>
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

    /// Strong indexed `VecId` attached to `VecEndo<Nat::AsType>`, preserving vector length.
    zfn VecId<V: Vec::AsTrait<Nat::AsType>>: Vec::AsTrait<Nat::AsType, N = V::N> {
        V
    }
    impl<V: Vec::AsTrait<Nat::AsType>> VecId<V> as VecEndo<T = Nat::AsType>(V);

    /// Append one element to the end of a `Vec`, increasing length by 1.
    zfn VecSnoc<T: Type, V: Vec::AsTrait<T>, X: TypeCheck<T>>: Vec::AsTrait<T, N = Nat::Succ<V::N>> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => VCons<T, X, VNil<T>>,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                VCons<T, Head, VecSnoc::Call<T, Tail, X>>,
        }
    }

    /// Length-preserving vector reversal attached polymorphically to `VecEndo`.
    zfn VecReverse<T: Type, V: Vec::AsTrait<T>>: Vec::AsTrait<T, N = V::N> {
        use super::Vec::intro::*;
        match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VNil<T> => VNil<T>,
            VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                VecSnoc::Call<T, VecReverse::Call<T, Tail>, Head>,
        }
    }
    impl<T: Type, V: Vec::AsTrait<T>> VecReverse<T, V> as VecEndo<T = T>(V);

    /// Constant 1-element vector function (used by negative indexed-attachment UI tooth).
    zfn VecConst<V: Vec::AsTrait<Nat::AsType>>: Vec::AsTrait<Nat::AsType, N = Nat::Succ<Nat::Zero>> {
        Vec::VCons<Nat::AsType, Nat::Zero, Vec::VNil<Nat::AsType>>
    }

    /// Dependent indexed signature: `append : Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    decl zfn AppendSig<T: Type, V1: Vec::AsTrait<T>, V2: Vec::AsTrait<T>>:
        Vec::AsTrait<T, N = Add::Call<V1::N, V2::N>>;
    impl<T: Type, V1: Vec::AsTrait<T>, V2: Vec::AsTrait<T>>
        VecAppend<T, V1, V2> as AppendSig<T = T>(V1, V2);

    /// Type family `Fam(0) = Nat`, `Fam(S k) = Mode` for dependent codomain `DepPi`.
    zfn Fam<N: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match N {
            Zero => Nat::AsType,
            Succ<K: Nat::AsTrait> => Mode::AsType,
        }
    }

    /// Dependent Pi signature returning a value whose type depends on `N`.
    decl zfn DepPi<N: Nat::AsTrait>: TypeCheck<Fam::Call<N>>;

    /// Dependent function attached to `DepPi`.
    zfn DepFn<N: Nat::AsTrait>: TypeCheck<Fam::Call<N>> {
        use Nat::intro::*;
        match N {
            Zero => Nat::Zero,
            Succ<K: Nat::AsTrait> => Mode::Safe,
        }
    }
    impl<N: Nat::AsTrait> DepFn<N> as DepPi(N);

    /// Call-bearing cell bound signature (`IfZeroOr::Call<Nat::AsType, N>` in a cell bound).
    decl zfn HeadDecl<N: Nat::AsTrait, H: TypeCheck<IfZeroOr::Call<Nat::AsType, N>>>:
        TypeCheck<Unit::AsType>;

    /// Function attached to `HeadDecl`.
    zfn HeadFn<N: Nat::AsTrait, H: TypeCheck<IfZeroOr::Call<Nat::AsType, N>>>:
        TypeCheck<Unit::AsType>
    {
        Unit::Tt
    }
    impl<N: Nat::AsTrait, H: TypeCheck<IfZeroOr::Call<Nat::AsType, N>>>
        HeadFn<N, H> as HeadDecl(N, H);

    /// Three-deep un-staged nested call; `CanCall` exposes no inner callees.
    zfn ThreeDeep<N: Nat::AsTrait>: Nat::AsTrait {
        Double::Call<Double::Call<Inc::Call<N>>>
    }
}
