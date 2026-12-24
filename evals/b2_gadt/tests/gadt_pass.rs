//! Compile-time and runtime verification tests for `du-t3-dx-bench-gadt`.

use du_t3::{IsDefEq, OfType, Type};
use du_t3::std::{TFin, TNat, TPair, TVec};

use du_t3_dx_bench_gadt::{
    FinToNat, GuardEqNat, HalfCeil, LastOr, PairSum, Replicate, SafeHead, VecAppend, VecIndex,
    VecZip,
};

fn assert_defeq<T: Type, L: OfType<T> + IsDefEq<R>, R: OfType<T>>() {}

type N0 = TNat::lit!(0);
type N1 = TNat::lit!(1);
type N2 = TNat::lit!(2);
type N3 = TNat::lit!(3);
type N4 = TNat::lit!(4);
type N5 = TNat::lit!(5);
type N7 = TNat::lit!(7);

type V123 = TVec::lit![TNat::AsType; N1, N2, N3];
type V45 = TVec::lit![TNat::AsType; N4, N5];
type V12345 = TVec::lit![TNat::AsType; N1, N2, N3, N4, N5];

#[test]
fn gadt_head_last_replicate_append() {
    assert_defeq::<TNat::AsType, SafeHead<TNat::AsType, N2, V123>, N1>();
    assert_defeq::<TNat::AsType, LastOr<TNat::AsType, V123, N0>, N3>();
    assert_defeq::<TNat::AsType, LastOr<TNat::AsType, TVec::VNil<TNat::AsType>, N7>, N7>();
    assert_defeq::<
        TVec::AsType<TNat::AsType, N3>,
        Replicate<TNat::AsType, N3, N2>,
        TVec::lit![TNat::AsType; N2, N2, N2],
    >();
    assert_defeq::<TVec::AsType<TNat::AsType, N5>, VecAppend<TNat::AsType, V123, V45>, V12345>();
    assert_defeq::<TNat::AsType, GuardEqNat<TNat::Add<N2, N3>, N5>, N5>();
}

#[test]
fn gadt_pi_motive_zip_and_index() {
    type Zipped = VecZip<TNat::AsType, TNat::AsType, V45, TVec::lit![TNat::AsType; N1, N2]>;
    type FirstPair = SafeHead<TPair::AsType<TNat::AsType, TNat::AsType>, N1, Zipped>;
    assert_defeq::<TNat::AsType, TPair::Fst<TNat::AsType, TNat::AsType, FirstPair>, N4>();
    assert_defeq::<TNat::AsType, TPair::Snd<TNat::AsType, TNat::AsType, FirstPair>, N1>();

    assert_defeq::<TNat::AsType, VecIndex<TNat::AsType, V123, TFin::lit!(0 below 3)>, N1>();
    assert_defeq::<TNat::AsType, VecIndex<TNat::AsType, V123, TFin::lit!(2 below 3)>, N3>();
    assert_defeq::<TNat::AsType, FinToNat<TFin::lit!(2 below 3)>, N2>();
}

#[test]
fn gadt_below_depth2_recursion() {
    assert_defeq::<TNat::AsType, HalfCeil<N0>, N0>();
    assert_defeq::<TNat::AsType, HalfCeil<N1>, N1>();
    assert_defeq::<TNat::AsType, HalfCeil<N2>, N1>();
    assert_defeq::<TNat::AsType, HalfCeil<N3>, N2>();
    assert_defeq::<TNat::AsType, HalfCeil<N7>, N4>();

    assert_defeq::<TNat::AsType, PairSum<TVec::VNil<TNat::AsType>>, N0>();
    assert_defeq::<TNat::AsType, PairSum<TVec::lit![TNat::AsType; N5]>, N5>();
    assert_defeq::<TNat::AsType, PairSum<V12345>, TNat::lit!(15)>();
    assert_eq!(TNat::to_usize::<PairSum<V12345>>(), 15);
}
