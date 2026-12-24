//! Integration tests for Tier-2 Eval B5 (`b5_kernels`).

du_t3::setup!();
use du_t3::std::TNat;
use du_t3_eval_b5_kernels::*;

type L23 = Eval<MakeLayout<Dim::lit!(2), Dim::lit!(3)>>;
type L32 = Eval<MakeLayout<Dim::lit!(3), Dim::lit!(2)>>;
type L22 = Eval<MakeLayout<Dim::lit!(2), Dim::lit!(2)>>;
type L16 = Eval<MakeLayout<Dim::lit!(1), Dim::lit!(6)>>;

#[test]
fn linear_indexing_and_addition() {
    let a = Grid::<L23>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let b = Grid::<L23>::from_vec(vec![10.0, 20.0, 30.0, 40.0, 50.0, 60.0]);
    type Idx0 = SliceIdx::IZero<Dim::lit!(6)>;
    type Idx2 = SliceIdx::ISucc<Dim::lit!(5), SliceIdx::ISucc<Dim::lit!(4), SliceIdx::IZero<Dim::lit!(4)>>>;
    assert_eq!(get_linear::<L23, Idx0>(&a), 1.0);
    assert_eq!(get_linear::<L23, Idx2>(&a), 3.0);

    let sum = add_grids(&a, &b);
    assert_eq!(sum.as_slice(), &[11.0, 22.0, 33.0, 44.0, 55.0, 66.0]);
}

#[test]
fn transpose_reshape_and_matmul_without_turbofish() {
    let a = Grid::<L23>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let tr: TransposedGrid<L23> = transpose(&a);
    assert_eq!(tr.as_slice(), &[1.0, 4.0, 2.0, 5.0, 3.0, 6.0]);

    let prod: Grid<L22> = matmul_2d(&a, &tr);
    assert_eq!(prod.as_slice(), &[14.0, 32.0, 32.0, 77.0]);

    let flat: Grid<L16> = reshape(a);
    assert_eq!(flat.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);

    let tr_as_l32: Grid<L32> = tr;
    assert_eq!(tr_as_l32.as_slice().len(), 6);
}

#[test]
fn signal_concat_and_window() {
    let s1 = Signal::<Dim::lit!(2)>::from_vec(vec![1.0, 2.0]);
    let s2 = Signal::<Dim::lit!(3)>::from_vec(vec![3.0, 4.0, 5.0]);
    let s5: Signal<Dim::lit!(5)> = concat_signals(&s1, &s2);
    assert_eq!(s5.as_slice(), &[1.0, 2.0, 3.0, 4.0, 5.0]);

    let w = slice_window::<TNat::lit!(1), Dim::lit!(3), _>(&s5);
    assert_eq!(w.as_slice(), &[2.0, 3.0, 4.0]);
}
