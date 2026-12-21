//! Stress tests for nested, multi-arg, recursive, and parameter-position
//! type-level index expressions under the `__LocalEval` polarity law.

du_t3::setup!();

use du_t3::std::{TNat, TVec};
use crate::common::assert_defeq;

du_t3::program! {
    use zfn TNat::{Add, Mul};
    use zfn TVec::{Append, Head, Snoc};

    /// Recursive `Double<N> = 2 * N` (`Double<Succ<K>> == Succ<Succ<Double<K>>>`).
    zfn Double<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => TNat::Succ<TNat::Succ<Double<K>>>,
        }
    }

    /// 1. 3-level left-nested index: `Add<Add<Add<V1::N, V2::N>, V3::N>, V4::N>`.
    zfn QuadAppend<
        T: Type,
        V1: TVec::Value<T>,
        V2: TVec::Value<T>,
        V3: TVec::Value<T>,
        V4: TVec::Value<T>,
    >: TVec::Value<T, N: TNat::Value = TNat::Add<TNat::Add<TNat::Add<V1::N, V2::N>, V3::N>, V4::N>> {
        TVec::Append<T, TVec::Append<T, TVec::Append<T, V1, V2>, V3>, V4>
    }

    /// 2. Nested calls in BOTH arguments: `Add<Add<V1::N, V2::N>, Add<V3::N, V4::N>>`.
    zfn BalancedQuadAppend<
        T: Type,
        V1: TVec::Value<T>,
        V2: TVec::Value<T>,
        V3: TVec::Value<T>,
        V4: TVec::Value<T>,
    >: TVec::Value<T, N: TNat::Value = TNat::Add<TNat::Add<V1::N, V2::N>, TNat::Add<V3::N, V4::N>>> {
        TVec::Append<T, TVec::Append<T, V1, V2>, TVec::Append<T, V3, V4>>
    }

    /// 3. Recursive `PureIh` with `N = Double<V::N>`.
    zfn VecStutter<T: Type, V: TVec::Value<T>>: TVec::Value<T, N: TNat::Value = Double<V::N>> {
        use TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = V::N> {
            VNil<T> => VNil<T>,
            VCons<T, H: OfType<T>, Tail: TVec::Value<T>> =>
                VCons<T, H, VCons<T, H, VecStutter<T, Tail>>>,
        }
    }

    /// 4. Nested unary `zfn` in return index: `N = Double<Double<V::N>>`.
    zfn VecQuadruple<T: Type, V: TVec::Value<T>>: TVec::Value<T, N: TNat::Value = Double<Double<V::N>>> {
        VecStutter<T, VecStutter<T, V>>
    }

    /// 5. Ctor wrapping a `zfn` in return index: `N = Succ<Add<V1::N, V2::N>>`.
    zfn VecConsAppend<
        T: Type,
        X: OfType<T>,
        V1: TVec::Value<T>,
        V2: TVec::Value<T>,
    >: TVec::Value<T, N: TNat::Value = TNat::Succ<TNat::Add<V1::N, V2::N>>> {
        TVec::VCons<T, X, TVec::Append<T, V1, V2>>
    }

    /// 6. `zfn` wrapping a ctor in return index: `N = Add<Succ<V1::N>, V2::N>`.
    zfn VecAppendSnoc<
        T: Type,
        X: OfType<T>,
        V1: TVec::Value<T>,
        V2: TVec::Value<T>,
    >: TVec::Value<T, N: TNat::Value = TNat::Add<TNat::Succ<V1::N>, V2::N>> {
        TVec::Append<T, TVec::Snoc<T, V1, X>, V2>
    }

    /// 7. Mixing `Add` and `Double` in both args: `N = Add<Double<V1::N>, Double<V2::N>>`.
    zfn VecDoubleConcat<
        T: Type,
        V1: TVec::Value<T>,
        V2: TVec::Value<T>,
    >: TVec::Value<T, N: TNat::Value = TNat::Add<Double<V1::N>, Double<V2::N>>> {
        TVec::Append<T, VecStutter<T, V1>, VecStutter<T, V2>>
    }

    /// 8. Symbolic `Mul<Succ<K>, V::N> == Add<V::N, Mul<K, V::N>>` inside `PureIh`.
    zfn VecRepeatConcat<T: Type, N: TNat::Value, V: TVec::Value<T>>:
        TVec::Value<T, N: TNat::Value = TNat::Mul<N, V::N>>
    {
        match N {
            TNat::Zero => TVec::VNil<T>,
            TNat::Succ<K: TNat::Value> => TVec::Append<T, V, VecRepeatConcat<T, K, V>>,
        }
    }

    /// 9. Parameter-position compound index `N = Add<Succ<K>, M>` reducing to `Succ<Add<K, M>>`.
    zfn VecHeadOfNonEmptyAppend<
        T: Type,
        K: TNat::Value,
        M: TNat::Value,
        V: TVec::Value<T, N: TNat::Value = TNat::Add<TNat::Succ<K>, M>>,
    >: OfType<T> {
        TVec::Head<T, TNat::Add<K, M>, V>
    }

    /// 10. Dependent intermediate `let` indices (`let K = Add<V1::N, V2::N>;`
    ///     used inside `let W: TVec::Value<T, N = K>` and `let Z: TVec::Value<T, N = Add<K, K>>`).
    zfn VecDependentLetIndex<
        T: Type,
        V1: TVec::Value<T>,
        V2: TVec::Value<T>,
    >: TVec::Value<
        T,
        N = TNat::Add<TNat::Add<V1::N, V2::N>, TNat::Add<V1::N, V2::N>>,
    > {
        let K: TNat::Value = TNat::Add<V1::N, V2::N>;
        let W: TVec::Value<T, N = K> = TVec::Append<T, V1, V2>;
        let Z: TVec::Value<T, N = TNat::Add<K, K>> = TVec::Append<T, W, W>;
        Z
    }
}

#[test]
fn index_shenanigans_compute() {
    type V1 = TVec::lit![TNat::AsType; TNat::lit!(1)];
    type V2 = TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)];
    type V3 = TVec::lit![TNat::AsType; TNat::lit!(4)];
    type V4 = TVec::lit![TNat::AsType; TNat::lit!(5)];

    assert_defeq::<
        QuadAppend<TNat::AsType, V1, V2, V3, V4>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3), TNat::lit!(4), TNat::lit!(5)],
    >();
    assert_defeq::<
        BalancedQuadAppend<TNat::AsType, V1, V2, V3, V4>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3), TNat::lit!(4), TNat::lit!(5)],
    >();
    assert_defeq::<
        VecStutter<TNat::AsType, V2>,
        TVec::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(2), TNat::lit!(3), TNat::lit!(3)],
    >();
    assert_defeq::<
        VecQuadruple<TNat::AsType, V1>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(1), TNat::lit!(1), TNat::lit!(1)],
    >();
    assert_defeq::<
        VecConsAppend<TNat::AsType, TNat::lit!(0), V1, V3>,
        TVec::lit![TNat::AsType; TNat::lit!(0), TNat::lit!(1), TNat::lit!(4)],
    >();
    assert_defeq::<
        VecAppendSnoc<TNat::AsType, TNat::lit!(9), V1, V3>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(9), TNat::lit!(4)],
    >();
    assert_defeq::<
        VecDoubleConcat<TNat::AsType, V1, V3>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(1), TNat::lit!(4), TNat::lit!(4)],
    >();
    assert_defeq::<
        VecRepeatConcat<TNat::AsType, TNat::lit!(3), V1>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(1), TNat::lit!(1)],
    >();
    assert_defeq::<
        VecHeadOfNonEmptyAppend<TNat::AsType, TNat::lit!(0), TNat::lit!(2), TVec::Append<TNat::AsType, V1, V2>>,
        TNat::lit!(1),
    >();
    assert_defeq::<
        VecDependentLetIndex<TNat::AsType, V1, V2>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3), TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
    >();
}
