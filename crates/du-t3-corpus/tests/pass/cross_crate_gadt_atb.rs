//! Cross-crate indexed-GADT matching with arm-field ATB index refinements
//! (`Tail: Vec::AsTrait<T, N = K>`, `Prev: Fin::AsTrait<N = K>`).
//!
//! All indexed domains (`Nat`, `Fin`, `Vec`) come from the upstream
//! `du_t3_corpus` crate (not `du-t3-std`, and not the same `du_t3::program!`
//! block as the matching `zfn`s below).

du_t3::setup!();
use du_t3_corpus::{Fin, Nat, Vec as CorpusVec};
use crate::common::*;

du_t3::program! {
    /// Cross-crate `Vec` tail: the `VCons` arm refines `Tail`'s `N` index
    /// directly against the ambient parameter `K`.
    zfn CrossCrateTail<
        T: Type,
        K: Nat::AsTrait,
        V: CorpusVec::AsTrait<T, N = Nat::Succ<K>>,
    >: CorpusVec::AsTrait<T, N = K> {
        use CorpusVec::intro::*;
        match V as CorpusVec::AsTrait<T, N: Nat::AsTrait = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: TypeCheck<T>, Tail: CorpusVec::AsTrait<T, N = K>> => Tail,
        }
    }

    /// Cross-crate `Vec` head for a length-`Succ<K>` vector.
    zfn CrossCrateHead<
        T: Type,
        K: Nat::AsTrait,
        V: CorpusVec::AsTrait<T, N = Nat::Succ<K>>,
    >: TypeCheck<T> {
        use CorpusVec::intro::*;
        match V as CorpusVec::AsTrait<T, N: Nat::AsTrait = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: TypeCheck<T>, Tail: CorpusVec::AsTrait<T, N = K>> => Head,
        }
    }

    /// Recursive step of cross-crate `Vec` indexing: refining `Tail`'s length
    /// to `N = K` unifies `Tail::N` with `Prev::N` so the recursive call
    /// `CrossCrateIndex::Call<T, Tail, Prev>` typechecks at definition time.
    zfn CrossCrateStep<
        T: Type,
        K: Nat::AsTrait,
        Prev: Fin::AsTrait<N = K>,
        V: CorpusVec::AsTrait<T, N = Nat::Succ<K>>,
    >: TypeCheck<T> {
        use CorpusVec::intro::*;
        match V as CorpusVec::AsTrait<T, N: Nat::AsTrait = Nat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: TypeCheck<T>, Tail: CorpusVec::AsTrait<T, N = K>> =>
                CrossCrateIndex::Call<T, Tail, Prev>,
        }
    }

    /// Cross-crate bounded indexing into `du_t3_corpus::Vec` by
    /// `du_t3_corpus::Fin`.
    zfn CrossCrateIndex<
        T: Type,
        V: CorpusVec::AsTrait<T, N = Ix::N>,
        Ix: Fin::AsTrait,
    >: TypeCheck<T> {
        use Fin::intro::*;
        match Ix as Fin::AsTrait<N: Nat::AsTrait = Ix::N> {
            FZero<K: Nat::AsTrait> => CrossCrateHead::Call<T, K, V>,
            FSucc<Prev: Fin::AsTrait> => CrossCrateStep::Call<T, Prev::N, Prev, V>,
        }
    }

    /// Local optional wrapper around a `Fin` strictly below `K`.
    zenum MaybeFin<K: Nat::AsTrait> {
        NoFin<K>,
        YesFin<K, Inner: Fin::AsTrait<N = K>>,
    }

    /// Cross-crate `Fin` predecessor: the `FSucc` arm refines `Prev`'s bound
    /// directly against the ambient parameter `K`.
    zfn CrossCrateFinPred<
        K: Nat::AsTrait,
        Ix: Fin::AsTrait<N = Nat::Succ<K>>,
    >: MaybeFin::AsTrait<K> {
        use Fin::intro::*;
        match Ix as Fin::AsTrait<N: Nat::AsTrait = Nat::Succ<K>> {
            FZero<M: Nat::AsTrait> => MaybeFin::NoFin<K>,
            FSucc<Prev: Fin::AsTrait<N = K>> => MaybeFin::YesFin<K, Prev>,
        }
    }
}

#[test]
fn cross_crate_vec_tail_with_arm_field_atb() {
    assert_defeq::<CrossCrateTail::Call<Nat::AsType, One, Vec12>, Vec2>();
    assert_defeq::<CrossCrateTail::Call<Nat::AsType, Zero, Vec2>, CorpusVec::VNil<Nat::AsType>>();

    /// Parametric check: `CrossCrateTail<T, K, VCons<T, H, Tail>> == Tail`.
    fn check_parametric<
        T: Type,
        K: Nat::AsTrait,
        H: TypeCheck<T>,
        Tail: CorpusVec::AsTrait<T, N = K>,
    >() {
        assert_defeq::<
            CrossCrateTail::Call<T, K, CorpusVec::VCons<T, H, Tail>>,
            Tail,
        >();
    }
    check_parametric::<Nat::AsType, One, One, Vec2>();
}

#[test]
fn cross_crate_vec_fin_index_with_arm_field_atb() {
    assert_defeq::<CrossCrateIndex::Call<Nat::AsType, Vec1234, Fin::lit!(0 below 4)>, One>();
    assert_defeq::<CrossCrateIndex::Call<Nat::AsType, Vec1234, Fin::lit!(1 below 4)>, Two>();
    assert_defeq::<CrossCrateIndex::Call<Nat::AsType, Vec1234, Fin::lit!(2 below 4)>, Three>();
    assert_defeq::<CrossCrateIndex::Call<Nat::AsType, Vec1234, Fin::lit!(3 below 4)>, Four>();
}

#[test]
fn cross_crate_fin_pred_with_arm_field_atb() {
    assert_defeq::<
        CrossCrateFinPred::Call<Two, Fin::lit!(0 below 3)>,
        MaybeFin::NoFin<Two>,
    >();
    assert_defeq::<
        CrossCrateFinPred::Call<Two, Fin::lit!(1 below 3)>,
        MaybeFin::YesFin<Two, Fin::lit!(0 below 2)>,
    >();
    assert_defeq::<
        CrossCrateFinPred::Call<Two, Fin::lit!(2 below 3)>,
        MaybeFin::YesFin<Two, Fin::lit!(1 below 2)>,
    >();
}
