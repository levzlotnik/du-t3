//! Clause-functions over the core domains and indexed `Vec`/`Fin`/`Eq`/`Expr`
//! operations (non-Pi).

du_t3::setup!();
use crate::*;
use crate::Expr as CorpusExpr;

du_t3::program! {
    use zfn Vec::{VHead as _, VTail as _};

    /// Double a natural number.
    zfn Double<N: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match N as Nat::Value {
            Zero => Zero,
            Succ<K: Nat::Value> => Succ<Succ<Double<K>>>,
        }
    }

    /// Increment a natural number.
    zfn Inc<N: Nat::Value>: Nat::Value {
        Nat::Succ<N>
    }

    /// Quadruple via nested direct calls.
    zfn Quadruple<N: Nat::Value>: Nat::Value {
        Double<Double<N>>
    }

    /// Addition on natural numbers.
    zfn Add<A: Nat::Value, B: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match A as Nat::Value {
            Zero => B,
            Succ<K: Nat::Value> => Succ<Add<K, B>>,
        }
    }

    /// Multiplication via `Add`.
    zfn Mul<A: Nat::Value, B: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match A as Nat::Value {
            Zero => Zero,
            Succ<K: Nat::Value> => Add<B, Mul<K, B>>,
        }
    }

    /// `ComputeBlock` `let`-telescope chaining `Add` and `Double`.
    zfn AddThenDouble<A: Nat::Value, B: Nat::Value>: Nat::Value {
        {
            let Sum: Nat::Value = Add<A, B>;
            Double<Sum>
        }
    }

    /// Double every element of a `List<Nat>`.
    zfn DoubleAll<L: List::Value<Nat::AsType>>: List::Value<Nat::AsType> {
        use List::intro::*;
        match L as List::Value<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::Value, Tail: List::Value<Nat::AsType>> =>
                match Double<Head> as Nat::Value {
                    Nat::Zero => Cons<Nat::AsType, Nat::Zero, DoubleAll<Tail>>,
                    Nat::Succ<D: Nat::Value> => Cons<Nat::AsType, Nat::Succ<D>, DoubleAll<Tail>>,
                },
        }
    }

    /// Polymorphic list concatenation.
    zfn Concat<T: Type, L1: List::Value<T>, L2: List::Value<T>>: List::Value<T> {
        use List::intro::*;
        match L1 as List::Value<T> {
            Nil<T> => L2,
            Cons<T, Head: OfType<T>, Tail: List::Value<T>> =>
                Cons<T, Head, Concat<T, Tail, L2>>,
        }
    }

    /// Nested polymorphic `Concat`.
    zfn DoubleConcat<T: Type, L1: List::Value<T>, L2: List::Value<T>, L3: List::Value<T>>: List::Value<T> {
        Concat<T, Concat<T, L1, L2>, L3>
    }

    /// Polymorphic second-projection.
    zfn Second<T: Type, L1: List::Value<T>, L2: List::Value<T>>: List::Value<T> {
        L2
    }

    /// Nested match: returns `L2` if `L1` is empty, otherwise checks `L2`.
    zfn SmartConcat<T: Type, L1: List::Value<T>, L2: List::Value<T>>: List::Value<T> {
        use List::intro::*;
        match L1 as List::Value<T> {
            Nil<T> => L2,
            Cons<T, Head: OfType<T>, Tail: List::Value<T>> => match L2 as List::Value<T> {
                Nil<T> => Cons<T, Head, Tail>,
                Cons<T, H2: OfType<T>, T2: List::Value<T>> =>
                    Cons<T, Head, Concat<T, Tail, Cons<T, H2, T2>>>,
            },
        }
    }

    /// Multi-recursive binary tree mirror.
    zfn MirrorTree<T: Type, Tr: Tree::Value<T>>: Tree::Value<T> {
        use Tree::intro::*;
        match Tr as Tree::Value<T> {
            Leaf<T, Val: OfType<T>> => Leaf<T, Val>,
            Node<T, Left: Tree::Value<T>, Right: Tree::Value<T>> =>
                Node<T, MirrorTree<T, Right>, MirrorTree<T, Left>>,
        }
    }

    /// Swap a `Pair` using top-level projections and a struct literal.
    zfn Swap<T1: Type, T2: Type, P: Pair::Value<T1, T2>>: Pair::Value<T2, T1> {
        Pair::Value<T2, T1> {
            type Fst = Pair::Snd<T1, T2, P>;
            type Snd = Pair::Fst<T1, T2, P>;
        }
    }

    /// Swap a `Pair` by pattern matching on `Pair::Data`.
    zfn SwapMatch<T1: Type, T2: Type, P: Pair::Value<T1, T2>>: Pair::Value<T2, T1> {
        match P as Pair::Value<T1, T2> {
            Pair::Data<T1, T2, I: Pair::Interface<T1, T2>> => Pair::Value<T2, T1> {
                type Fst = <I as Pair::Interface<T1, T2>>::Snd;
                type Snd = <I as Pair::Interface<T1, T2>>::Fst;
            },
        }
    }

    /// Construct a `Config` record with type-level tag and runtime `const`/`fn`.
    zfn MakeConfig<M: Mode::Value>: Config::Value {
        use Mode::intro::*;
        match M as Mode::Value {
            Fast => Config::Value {
                type Tag = Fast;
                const MAX_RETRIES: usize = 0;
                fn label() -> &'static str { "fast" }
            },
            Safe => Config::Value {
                type Tag = Safe;
                const MAX_RETRIES: usize = 3;
                fn label() -> &'static str { "safe" }
            },
        }
    }

    /// Match whose scrutinee is a call expression (`Double<N>`).
    zfn IsDoubleZero<N: Nat::Value>: Mode::Value {
        use Nat::intro::*;
        match Double<N> as Nat::Value {
            Zero => Mode::Fast,
            Succ<K: Nat::Value> => Mode::Safe,
        }
    }

    /// Match whose scrutinee is a `zstruct` projection of a call expression.
    zfn InvertConfigMode<C: Config::Value>: Mode::Value {
        use Mode::intro::*;
        match Config::Tag<C> as Mode::Value {
            Fast => Safe,
            Safe => Fast,
        }
    }

    /// Construct a `Pair` from two terms.
    zfn MakePair<T1: Type, T2: Type, A: OfType<T1>, B: OfType<T2>>: Pair::Value<T1, T2> {
        Pair::Value<T1, T2> {
            type Fst = A;
            type Snd = B;
        }
    }

    /// Double every element of a `Vec<Nat; N>`, preserving length `V::N`.
    zfn VecDoubleAll<V: Vec::Value<Nat::AsType>>: Vec::Value<Nat::AsType, N = V::N> {
        use super::Vec::intro::*;
        match V as Vec::Value<Nat::AsType, N: Nat::Value = V::N> {
            VNil<Nat::AsType> => VNil<Nat::AsType>,
            VCons<Nat::AsType, Head: Nat::Value, Tail: Vec::Value<Nat::AsType>> =>
                match Double<Head> as Nat::Value {
                    Nat::Zero => VCons<Nat::AsType, Nat::Zero, VecDoubleAll<Tail>>,
                    Nat::Succ<D: Nat::Value> => VCons<Nat::AsType, Nat::Succ<D>, VecDoubleAll<Tail>>,
                },
        }
    }

    /// Sum all elements of a `Vec<Nat; N>`.
    zfn VecSum<V: Vec::Value<Nat::AsType>>: Nat::Value {
        use super::Vec::intro::*;
        match V as Vec::Value<Nat::AsType, N: Nat::Value = V::N> {
            VNil<Nat::AsType> => Nat::Zero,
            VCons<Nat::AsType, Head: Nat::Value, Tail: Vec::Value<Nat::AsType>> =>
                Add<Head, VecSum<Tail>>,
        }
    }

    /// Length-preserving vector concatenation (`N = Add<V1::N, V2::N>`).
    zfn VecAppend<T: Type, V1: Vec::Value<T>, V2: Vec::Value<T>>:
        Vec::Value<T, N = Add<V1::N, V2::N>>
    {
        use super::Vec::intro::*;
        match V1 as Vec::Value<T, N: Nat::Value = V1::N> {
            VNil<T> => V2,
            VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> =>
                VCons<T, Head, VecAppend<T, Tail, V2>>,
        }
    }

    /// Chained vector concatenation (`N = Add<Add<V1::N, V2::N>, V3::N>`).
    zfn DoubleVecAppend<
        T: Type,
        V1: Vec::Value<T>,
        V2: Vec::Value<T>,
        V3: Vec::Value<T>,
    >: Vec::Value<T, N: Nat::Value = Add<Add<V1::N, V2::N>, V3::N>> {
        VecAppend<T, VecAppend<T, V1, V2>, V3>
    }

    /// The `FSucc` layers of a bounded index.
    zfn FinDepth<I: Fin::Value>: Nat::Value {
        use super::Fin::intro::*;
        match I as Fin::Value<N: Nat::Value = I::N> {
            FZero<K: Nat::Value> => Nat::Zero,
            FSucc<Prev: Fin::Value> => Nat::Succ<FinDepth<Prev>>,
        }
    }

    /// The tag of a typed expression.
    zfn ExprTag<E: CorpusExpr::Value>: Mode::Value {
        use super::CorpusExpr::intro::*;
        match E as CorpusExpr::Value<T: Type = E::T> {
            LitNat<N: Nat::Value> => Mode::Fast,
            LitMode<M: Mode::Value> => M,
            AddExpr<L: CorpusExpr::Value<T = Nat::AsType>, R: CorpusExpr::Value<T = Nat::AsType>> =>
                ExprTag<L>,
        }
    }

    /// Boxes a `Pair<Nat, List<Nat>>` through an inline struct literal whose
    /// type arguments are spelled out inside the constructor arguments.
    zfn BoxPair<X: OfType<Nat::AsType>, L: List::Value<Nat::AsType>>:
        Boxed::Value<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>
    {
        Boxed::Full<
            Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
            Pair::Value<Nat::AsType, List::AsType<Nat::AsType>> {
                type Fst = X;
                type Snd = L;
            },
        >
    }

    /// The first component of a boxed `Pair<Nat, List<Nat>>`.
    zfn BoxedFst<B: Boxed::Value<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>>:
        OfType<Nat::AsType>
    {
        match B as Boxed::Value<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> {
            Boxed::Full<
                Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
                C: Pair::Value<Nat::AsType, List::AsType<Nat::AsType>>
            > => Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, C>,
            Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> => Nat::Zero,
        }
    }

    /// The second component of a boxed `Pair<Nat, List<Nat>>`.
    zfn BoxedSnd<B: Boxed::Value<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>>:
        OfType<List::AsType<Nat::AsType>>
    {
        match B as Boxed::Value<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> {
            Boxed::Full<
                Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>,
                C: Pair::Value<Nat::AsType, List::AsType<Nat::AsType>>
            > => Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, C>,
            Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>> => List::Nil<Nat::AsType>,
        }
    }

    /// Large-eliminating discriminator (`Zero => P`, `Succ<_> => Unit::AsType`).
    zfn IfSuccOr<P: Type, M: Nat::Value>: Type {
        use Nat::intro::*;
        match M as Nat::Value {
            Zero => P,
            Succ<K: Nat::Value> => Unit::AsType,
        }
    }

    /// Exhaustive helper for total `VecHead` via constructive `IfSuccOr`.
    zfn VecHeadHelper<
        T: Type,
        V: Vec::Value<T>,
        H: OfType<IfSuccOr<T, V::N>>,
    >: OfType<T> {
        use super::Vec::intro::*;
        match V as Vec::Value<T, N: Nat::Value = V::N> {
            VNil<T> => H,
            VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> => Head,
        }
    }

    /// Total head of a non-empty vector `Vec<T; Succ<K>>`.
    zfn VecHead<T: Type, K: Nat::Value, V: Vec::Value<T, N = Nat::Succ<K>>>: OfType<T> {
        VecHeadHelper<T, V, Unit::Tt>
    }

    /// Predecessor on `Nat`: `Zero => Zero`, `Succ<K> => K`.
    zfn Pred<M: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match M as Nat::Value {
            Zero => Zero,
            Succ<K: Nat::Value> => K,
        }
    }

    /// Exhaustive helper for `VecTail` (`N = Pred<V::N>`).
    zfn VecTailHelper<T: Type, V: Vec::Value<T>>: Vec::Value<T, N = Pred<V::N>> {
        use super::Vec::intro::*;
        match V as Vec::Value<T, N: Nat::Value = V::N> {
            VNil<T> => VNil<T>,
            VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> => Tail,
        }
    }

    /// Total tail of a non-empty vector `Vec<T; Succ<K>>` returning `Vec<T; K>`.
    zfn VecTail<T: Type, K: Nat::Value, V: Vec::Value<T, N = Nat::Succ<K>>>:
        Vec::Value<T, N = K>
    {
        Vec::VTail<T, K, V>
    }

    /// Length-preserving zip of two same-length vectors.
    zfn VecZip<
        T1: Type,
        T2: Type,
        V1: Vec::Value<T1>,
        V2: Vec::Value<T2, N = V1::N>,
    >: Vec::Value<Pair::AsType<T1, T2>, N = V1::N> {
        use super::Vec::intro::*;
        match V1 as Vec::Value<T1, N: Nat::Value = V1::N> {
            VNil<T1> => VNil<Pair::AsType<T1, T2>>,
            VCons<T1, H1: OfType<T1>, T1s: Vec::Value<T1>> => VCons<
                Pair::AsType<T1, T2>,
                MakePair<T1, T2, H1, VecHead<T2, T1s::N, V2>>,
                VecZip<T1, T2, T1s, VecTail<T2, T1s::N, V2>>,
            >,
        }
    }

    /// Symmetry of propositional equality `Eq<T; A, B> -> Eq<T; B, A>`.
    zfn EqSym<T: Type, P: Eq::Value<T>>: Eq::Value<T, A = P::B, B = P::A> {
        use super::Eq::intro::*;
        match P as Eq::Value<T, A: OfType<T> = P::A, B: OfType<T> = P::B> {
            Refl<T, X: OfType<T>> => Refl<T, X>,
        }
    }

    /// Transitivity of propositional equality `Eq<T; A, B> -> Eq<T; B, C> -> Eq<T; A, C>`.
    zfn EqTrans<
        T: Type,
        P1: Eq::Value<T>,
        P2: Eq::Value<T, A = P1::B>,
    >: Eq::Value<T, A = P1::A, B = P2::B> {
        use super::Eq::intro::*;
        match P1 as Eq::Value<T, A: OfType<T> = P1::A, B: OfType<T> = P1::B> {
            Refl<T, X: OfType<T>> => P2,
        }
    }

    /// Large-eliminating discriminator (`Zero => Unit::AsType`, `Succ<_> => P`).
    zfn IfZeroOr<P: Type, M: Nat::Value>: Type {
        use Nat::intro::*;
        match M as Nat::Value {
            Zero => Unit::AsType,
            Succ<K: Nat::Value> => P,
        }
    }

    /// Ex falso quodlibet via kernel `Void::Absurd`.
    zfn FromVoid<T: Type, V: Void::Value>: OfType<T> {
        Void::Absurd<T, V>
    }

    /// Strong indexed `VecId`, preserving vector length.
    zfn VecId<V: Vec::Value<Nat::AsType>>: Vec::Value<Nat::AsType, N = V::N> {
        V
    }

    /// Append one element to the end of a `Vec`, increasing length by 1.
    zfn VecSnoc<T: Type, V: Vec::Value<T>, X: OfType<T>>: Vec::Value<T, N = Nat::Succ<V::N>> {
        use super::Vec::intro::*;
        match V as Vec::Value<T, N: Nat::Value = V::N> {
            VNil<T> => VCons<T, X, VNil<T>>,
            VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> =>
                VCons<T, Head, VecSnoc<T, Tail, X>>,
        }
    }

    /// Length-preserving vector reversal.
    zfn VecReverse<T: Type, V: Vec::Value<T>>: Vec::Value<T, N = V::N> {
        use super::Vec::intro::*;
        match V as Vec::Value<T, N: Nat::Value = V::N> {
            VNil<T> => VNil<T>,
            VCons<T, Head: OfType<T>, Tail: Vec::Value<T>> =>
                VecSnoc<T, VecReverse<T, Tail>, Head>,
        }
    }

    /// Constant 1-element vector function.
    zfn VecConst<V: Vec::Value<Nat::AsType>>: Vec::Value<Nat::AsType, N = Nat::Succ<Nat::Zero>> {
        Vec::VCons<Nat::AsType, Nat::Zero, Vec::VNil<Nat::AsType>>
    }

    /// Type family `Fam(0) = Nat`, `Fam(S k) = Mode`.
    zfn Fam<N: Nat::Value>: Type {
        use Nat::intro::*;
        match N {
            Zero => Nat::AsType,
            Succ<K: Nat::Value> => Mode::AsType,
        }
    }

    /// Dependent function returning a value whose type depends on `N`.
    zfn DepFn<N: Nat::Value>: OfType<Fam<N>> {
        use Nat::intro::*;
        match N {
            Zero => Nat::Zero,
            Succ<K: Nat::Value> => Mode::Safe,
        }
    }

    /// Three-deep un-staged nested call.
    zfn ThreeDeep<N: Nat::Value>: Nat::Value {
        Double<Double<Inc<N>>>
    }
}
