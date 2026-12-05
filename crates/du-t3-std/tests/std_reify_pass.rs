//! Runtime reification of the standard library's type-level terms: `Nat`,
//! `Bool`, `Ordering`, and `Fin` lift compile-time values to runtime
//! `usize` / `bool` / `core::cmp::Ordering` constants, including through
//! normalized operation calls and a vector's length index.

du_t3::setup!();

use du_t3::std::{Bool, Fin, Nat, Ordering};

/// Reifying a literal is a compile-time constant.
const FOUR: usize = Nat::to_usize::<Nat::lit!(4)>();

#[test]
fn nat_reification() {
    assert_eq!(FOUR, 4);
    assert_eq!(Nat::to_usize::<Nat::Zero>(), 0);
    assert_eq!(Nat::to_usize::<Nat::lit!(7)>(), 7);
    assert_eq!(Nat::to_usize::<Nat::Add::Call<Nat::lit!(2), Nat::lit!(3)>>(), 5);
    assert_eq!(Nat::to_usize::<Nat::Mul::Call<Nat::lit!(3), Nat::lit!(4)>>(), 12);
    assert_eq!(Nat::to_usize::<Nat::Sub::Call<Nat::lit!(9), Nat::lit!(4)>>(), 5);

    const TWO: usize = Nat::to_usize::<Nat::lit!(2)>();
    assert_eq!(TWO + 2, 4);
}

#[test]
fn bool_reification() {
    assert!(Bool::to_bool::<Bool::True>());
    assert!(!Bool::to_bool::<Bool::False>());
    assert!(!Bool::to_bool::<Bool::Not::Call<Bool::True>>());
    assert!(Bool::to_bool::<Bool::And::Call<Bool::True, Bool::True>>());
}

#[test]
fn ordering_reification() {
    assert_eq!(
        Ordering::to_ordering::<Ordering::Less>(),
        core::cmp::Ordering::Less
    );
    assert_eq!(
        Ordering::to_ordering::<Ordering::Equal>(),
        core::cmp::Ordering::Equal
    );
    assert_eq!(
        Ordering::to_ordering::<Ordering::Greater>(),
        core::cmp::Ordering::Greater
    );
    assert_eq!(
        Ordering::to_ordering::<Nat::Cmp::Call<Nat::lit!(1), Nat::lit!(3)>>(),
        core::cmp::Ordering::Less
    );
}

#[test]
fn fin_reification() {
    type ThirdOfFive = Fin::lit!(2 below 5);
    type FirstOfOne = Fin::lit!(0 below 1);
    assert_eq!(Fin::to_usize::<ThirdOfFive>(), 2);
    assert_eq!(Fin::bound::<ThirdOfFive>(), 5);
    assert_eq!(Fin::to_usize::<FirstOfOne>(), 0);
    assert_eq!(Fin::bound::<FirstOfOne>(), 1);

    const TWO: usize = Fin::to_usize::<Fin::lit!(2 below 5)>();
    assert_eq!(TWO, 2);
}

#[test]
fn vector_length_reification() {
    type V = du_t3::std::Vec::lit![Nat::AsType; Nat::lit!(9), Nat::lit!(8), Nat::lit!(7)];
    type VN = <V as du_t3::std::Vec::HasElim<Nat::AsType>>::N;
    assert_eq!(Nat::to_usize::<VN>(), 3);

    type Empty = du_t3::std::Vec::VNil<Nat::AsType>;
    type EmptyN = <Empty as du_t3::std::Vec::HasElim<Nat::AsType>>::N;
    assert_eq!(Nat::to_usize::<EmptyN>(), 0);
}
