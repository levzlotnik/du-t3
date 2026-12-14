//! Runtime reification of the standard library's type-level terms: `TNat`,
//! `TBool`, `TOrdering`, and `TFin` lift compile-time values to runtime
//! `usize` / `bool` / `core::cmp::Ordering` constants, including through
//! normalized operation calls and a vector's length index.

#![cfg(feature = "std")]

du_t3::setup!();

use du_t3::std::{TBool, TFin, TNat, TOrdering};

/// Reifying a literal is a compile-time constant.
const FOUR: usize = TNat::to_usize::<TNat::lit!(4)>();

#[test]
fn nat_reification() {
    assert_eq!(FOUR, 4);
    assert_eq!(TNat::to_usize::<TNat::Zero>(), 0);
    assert_eq!(TNat::to_usize::<TNat::lit!(7)>(), 7);
    assert_eq!(TNat::to_usize::<TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>>(), 5);
    assert_eq!(TNat::to_usize::<TNat::Mul::Call<TNat::lit!(3), TNat::lit!(4)>>(), 12);
    assert_eq!(TNat::to_usize::<TNat::Sub::Call<TNat::lit!(9), TNat::lit!(4)>>(), 5);

    const TWO: usize = TNat::to_usize::<TNat::lit!(2)>();
    assert_eq!(TWO + 2, 4);
}

#[test]
fn bool_reification() {
    assert!(TBool::to_bool::<TBool::True>());
    assert!(!TBool::to_bool::<TBool::False>());
    assert!(!TBool::to_bool::<TBool::Not::Call<TBool::True>>());
    assert!(TBool::to_bool::<TBool::And::Call<TBool::True, TBool::True>>());
}

#[test]
fn ordering_reification() {
    assert_eq!(
        TOrdering::to_ordering::<TOrdering::Less>(),
        core::cmp::Ordering::Less
    );
    assert_eq!(
        TOrdering::to_ordering::<TOrdering::Equal>(),
        core::cmp::Ordering::Equal
    );
    assert_eq!(
        TOrdering::to_ordering::<TOrdering::Greater>(),
        core::cmp::Ordering::Greater
    );
    assert_eq!(
        TOrdering::to_ordering::<TNat::Cmp::Call<TNat::lit!(1), TNat::lit!(3)>>(),
        core::cmp::Ordering::Less
    );
}

#[test]
fn fin_reification() {
    type ThirdOfFive = TFin::lit!(2 below 5);
    type FirstOfOne = TFin::lit!(0 below 1);
    assert_eq!(TFin::to_usize::<ThirdOfFive>(), 2);
    assert_eq!(TFin::bound::<ThirdOfFive>(), 5);
    assert_eq!(TFin::to_usize::<FirstOfOne>(), 0);
    assert_eq!(TFin::bound::<FirstOfOne>(), 1);

    const TWO: usize = TFin::to_usize::<TFin::lit!(2 below 5)>();
    assert_eq!(TWO, 2);
}

#[test]
fn vector_length_reification() {
    type V = du_t3::std::TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8), TNat::lit!(7)];
    type VN = <V as du_t3::std::TVec::HasElim<TNat::AsType>>::N;
    assert_eq!(TNat::to_usize::<VN>(), 3);

    type Empty = du_t3::std::TVec::VNil<TNat::AsType>;
    type EmptyN = <Empty as du_t3::std::TVec::HasElim<TNat::AsType>>::N;
    assert_eq!(TNat::to_usize::<EmptyN>(), 0);
}
