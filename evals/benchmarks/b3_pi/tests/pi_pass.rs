//! Compile-time and runtime verification tests for `du-t3-dx-bench-pi`.

use du_t3::{IsDefEq, OfType, Type};
use du_t3::std::{TBool, TFn, TList, TNat, TVec};

use du_t3_dx_bench_pi::{
    AddOne__Lambda, ApplyTwice, Compose, DefaultFam__Lambda, DepFam, Fam, Flip, IsTwo__Lambda,
    ListFilter, ListFoldl, ListFoldr, NatAdd__Lambda, PolyId__Lambda, RunTransform, TFn2, TPred,
    VecRev__Lambda, VecTransform,
};

fn assert_defeq<T: Type, L: OfType<T> + IsDefEq<R>, R: OfType<T>>() {}
fn assert_type_eq<L: Type + IsDefEq<R>, R: Type>() {}

type N0 = TNat::lit!(0);
type N1 = TNat::lit!(1);
type N2 = TNat::lit!(2);
type N3 = TNat::lit!(3);
type N5 = TNat::lit!(5);

#[test]
fn large_elim_and_dependent_pi() {
    assert_type_eq::<Fam<N0>, TBool::AsType>();
    assert_type_eq::<Fam<N1>, TNat::AsType>();

    type DepFn = DepFam::Lambda<DefaultFam__Lambda>;
    assert_defeq::<TBool::AsType, DepFam::App<DepFn, N0>, TBool::True>();
    assert_defeq::<TNat::AsType, DepFam::App<DepFn, N2>, N0>();
}

#[test]
fn higher_order_tfn_tfn2_and_tpred() {
    type IdNat = TFn::Lambda<TNat::AsType, TNat::AsType, PolyId__Lambda>;
    type Inc = TFn::Lambda<TNat::AsType, TNat::AsType, AddOne__Lambda>;
    type Eq2Fn = TFn::Lambda<TNat::AsType, TBool::AsType, IsTwo__Lambda>;
    type Eq2Pred = TPred::Lambda<TNat::AsType, IsTwo__Lambda>;
    type AddFn = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, NatAdd__Lambda>;

    assert_defeq::<TNat::AsType, TFn::App<TNat::AsType, TNat::AsType, IdNat, N3>, N3>();
    assert_defeq::<TNat::AsType, ApplyTwice<TNat::AsType, Inc, N3>, N5>();
    assert_defeq::<
        TBool::AsType,
        Compose<TNat::AsType, TNat::AsType, TBool::AsType, Inc, Eq2Fn, N1>,
        TBool::True,
    >();
    assert_defeq::<
        TBool::AsType,
        Compose<TNat::AsType, TNat::AsType, TBool::AsType, Inc, Eq2Fn, N2>,
        TBool::False,
    >();

    type L123 = TList::lit![TNat::AsType; N1, N2, N3];
    assert_defeq::<
        TNat::AsType,
        ListFoldl<TNat::AsType, TNat::AsType, L123, AddFn, N0>,
        TNat::lit!(6),
    >();
    assert_defeq::<
        TNat::AsType,
        ListFoldr<TNat::AsType, TNat::AsType, L123, AddFn, N0>,
        TNat::lit!(6),
    >();
    assert_defeq::<
        TList::AsType<TNat::AsType>,
        ListFilter<TNat::AsType, L123, Eq2Pred>,
        TList::lit![TNat::AsType; N2],
    >();

    assert_defeq::<TNat::AsType, Flip<TNat::AsType, TNat::AsType, TNat::AsType, AddFn, N2, N3>, N5>();

    type VA = TVec::lit![TNat::AsType; N1, N2];
    type VRev = VecTransform::Lambda<TNat::AsType, VecRev__Lambda>;
    assert_defeq::<
        TVec::AsType<TNat::AsType, N2>,
        RunTransform<TNat::AsType, VRev, VA>,
        TVec::lit![TNat::AsType; N2, N1],
    >();
}
