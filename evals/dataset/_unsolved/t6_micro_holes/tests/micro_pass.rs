//! Integration tests for the micro-hole task.

du_t3::setup!();
use du_t3::std::{TNat, TFn};
use du_t3_ds_t6_micro_holes::*;

#[test]
fn zfn_and_compute_block() {
    assert_defeq::<Inc<TNat::lit!(4)>, TNat::lit!(5)>();
    assert_defeq::<SumSucc<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(6)>();
}

#[test]
fn dependent_record_and_pi() {
    type P = MakePair<TNat::lit!(7), TNat::lit!(9)>;
    type NatDoubleSix = NatFn::App<NatFn::Lambda<Double__Lambda>, TNat::lit!(6)>;
    type FnDoubleFive = TFn::App<
        TNat::AsType,
        TNat::AsType,
        TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>,
        TNat::lit!(5),
    >;
    assert_defeq::<NatPair::Fst<P>, TNat::lit!(7)>();
    assert_defeq::<NatPair::Snd<P>, TNat::lit!(9)>();
    assert_defeq::<NatDoubleSix, TNat::lit!(12)>();
    assert_defeq::<FnDoubleFive, TNat::lit!(10)>();
}

#[test]
fn runtime_helper() {
    assert_eq!(add_usize::<TNat::lit!(8), TNat::lit!(4)>(), 12);
}