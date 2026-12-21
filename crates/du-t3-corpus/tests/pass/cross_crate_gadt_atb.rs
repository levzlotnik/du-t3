//! Cross-crate indexed-GADT matching with arm-field ATB index refinements
//! (`Tail: Vec::Value<T, N = K>`, `Prev: Fin::Value<N = K>`).

du_t3::setup!();
use du_t3_corpus::{Fin, Nat, Vec as CorpusVec};
use crate::common::*;

du_t3::program! {
    /// Cross-crate `Vec` tail: the `VCons` arm refines `Tail`'s `N` index
    /// directly against the ambient parameter `K`.
    zfn CrossCrateTail<
        T: Type,
        K: Nat::Value,
        V: CorpusVec::Value<T, N = Nat::Succ<K>>,
    >: CorpusVec::Value<T, N = K> {
        use CorpusVec::intro::*;
        match V as CorpusVec::Value<T, N: Nat::Value = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: CorpusVec::Value<T, N = K>> => Tail,
        }
    }

    /// Cross-crate `Vec` head for a length-`Succ<K>` vector.
    zfn CrossCrateHead<
        T: Type,
        K: Nat::Value,
        V: CorpusVec::Value<T, N = Nat::Succ<K>>,
    >: OfType<T> {
        use CorpusVec::intro::*;
        match V as CorpusVec::Value<T, N: Nat::Value = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: CorpusVec::Value<T, N = K>> => Head,
        }
    }

    /// Recursive step of cross-crate `Vec` indexing.
    zfn CrossCrateStep<
        T: Type,
        K: Nat::Value,
        Prev: Fin::Value<N = K>,
        V: CorpusVec::Value<T, N = Nat::Succ<K>>,
    >: OfType<T> {
        use CorpusVec::intro::*;
        match V as CorpusVec::Value<T, N: Nat::Value = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: CorpusVec::Value<T, N = K>> =>
                CrossCrateIndex<T, Tail, Prev>,
        }
    }

    /// Cross-crate bounded indexing into `du_t3_corpus::Vec` by
    /// `du_t3_corpus::Fin`.
    zfn CrossCrateIndex<
        T: Type,
        V: CorpusVec::Value<T, N = Ix::N>,
        Ix: Fin::Value,
    >: OfType<T> {
        use Fin::intro::*;
        match Ix as Fin::Value<N: Nat::Value = Ix::N> {
            FZero<K: Nat::Value> => CrossCrateHead<T, K, V>,
            FSucc<Prev: Fin::Value> => CrossCrateStep<T, Prev::N, Prev, V>,
        }
    }

    /// Local optional wrapper around a `Fin` strictly below `K`.
    zenum MaybeFin<K: Nat::Value> {
        NoFin<K>,
        YesFin<K, Inner: Fin::Value<N = K>>,
    }

    /// Cross-crate `Fin` predecessor: the `FSucc` arm refines `Prev`'s bound
    /// directly against the ambient parameter `K`.
    zfn CrossCrateFinPred<
        K: Nat::Value,
        Ix: Fin::Value<N = Nat::Succ<K>>,
    >: MaybeFin::Value<K> {
        use Fin::intro::*;
        match Ix as Fin::Value<N: Nat::Value = Nat::Succ<K>> {
            FZero<M: Nat::Value> => MaybeFin::NoFin<K>,
            FSucc<Prev: Fin::Value<N = K>> => MaybeFin::YesFin<K, Prev>,
        }
    }
}

#[test]
fn cross_crate_vec_tail_with_arm_field_atb() {
    assert_defeq::<CrossCrateTail<Nat::AsType, One, Vec12>, Vec2>();
    assert_defeq::<CrossCrateTail<Nat::AsType, Zero, Vec2>, CorpusVec::VNil<Nat::AsType>>();

    /// Parametric check: `CrossCrateTail<T, K, VCons<T, H, Tail>> == Tail`.
    fn check_parametric<
        T: Type,
        K: Nat::Value,
        H: OfType<T>,
        Tail: CorpusVec::Value<T, __NF: CorpusVec::Canonical<T, N: IsDefEq<K>>>,
    >() {
        assert_defeq::<
            CrossCrateTail<T, K, CorpusVec::VCons<T, H, Tail>>,
            Tail,
        >();
    }
    check_parametric::<Nat::AsType, One, One, Vec2>();
}

#[test]
fn cross_crate_vec_fin_index_with_arm_field_atb() {
    assert_defeq::<CrossCrateIndex<Nat::AsType, Vec1234, Fin::lit!(0 below 4)>, One>();
    assert_defeq::<CrossCrateIndex<Nat::AsType, Vec1234, Fin::lit!(1 below 4)>, Two>();
    assert_defeq::<CrossCrateIndex<Nat::AsType, Vec1234, Fin::lit!(2 below 4)>, Three>();
    assert_defeq::<CrossCrateIndex<Nat::AsType, Vec1234, Fin::lit!(3 below 4)>, Four>();
}

#[test]
fn cross_crate_fin_pred_with_arm_field_atb() {
    assert_defeq::<
        CrossCrateFinPred<Two, Fin::lit!(0 below 3)>,
        MaybeFin::NoFin<Two>,
    >();
    assert_defeq::<
        CrossCrateFinPred<Two, Fin::lit!(1 below 3)>,
        MaybeFin::YesFin<Two, Fin::lit!(0 below 2)>,
    >();
    assert_defeq::<
        CrossCrateFinPred<Two, Fin::lit!(2 below 3)>,
        MaybeFin::YesFin<Two, Fin::lit!(1 below 2)>,
    >();
}
