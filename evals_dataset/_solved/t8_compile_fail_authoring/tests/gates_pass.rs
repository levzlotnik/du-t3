//! Integration tests for the compile-fail authoring task.

du_t3::setup!();
use du_t3::std::{TBool, TNat};
use du_t3_ds_t8_compile_fail_authoring::gates::{assert_capacity, write_slot};
use du_t3_ds_t8_compile_fail_authoring::{Bounded, CanWrite, MakeBounded};

#[test]
fn dependent_witnesses_reduce() {
    type B = MakeBounded<TNat::lit!(2), TNat::lit!(5)>;
    assert_defeq::<Bounded::Len<B>, TNat::lit!(2)>();
    assert_defeq::<Bounded::Cap<B>, TNat::lit!(5)>();
    assert_defeq::<CanWrite<TNat::lit!(2), TNat::lit!(5)>, TBool::True>();
    assert_defeq::<CanWrite<TNat::lit!(5), TNat::lit!(5)>, TBool::False>();
}

#[test]
fn runtime_gates_reify() {
    assert_eq!(assert_capacity::<TNat::lit!(2), TNat::lit!(5)>(), 5);
    assert_eq!(write_slot::<TNat::lit!(2), TNat::lit!(5)>(), 2);
}