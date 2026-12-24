//! Integration tests for the Pi-extraction refactor.

du_t3::setup!();
use du_t3::std::{TList, TNat, TVec};
use du_t3_ds_t5_refactor_extract_pi::transforms::*;

type One = TNat::lit!(1);
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Four = TNat::lit!(4);
type Six = TNat::lit!(6);
type Nine = TNat::lit!(9);

type InputList = TList::lit![TNat::AsType; One, Two, Three];
type InputVec = TVec::lit![TNat::AsType; One, Two, Three];

type IncFn = NatFn::Lambda<Inc__Lambda>;
type DoubleFn = NatFn::Lambda<Double__Lambda>;
type SquareFn = NatFn::Lambda<Square__Lambda>;

type IncList = MapNat<IncFn, InputList>;
type ExpectedIncList = TList::lit![TNat::AsType; Two, Three, Four];
type DoubleVec = MapVec<DoubleFn, InputVec>;
type ExpectedDoubleVec = TVec::lit![TNat::AsType; Two, Four, Six];
type SquareList = MapNat<SquareFn, InputList>;
type ExpectedSquareList = TList::lit![TNat::AsType; One, Four, Nine];
type IncVec = MapVec<IncFn, InputVec>;
type ExpectedIncVec = TVec::lit![TNat::AsType; Two, Three, Four];

#[test]
fn pi_attachments_compute() {
    assert_defeq::<NatFn::App<IncFn, One>, Two>();
    assert_defeq::<NatFn::App<DoubleFn, Three>, Six>();
    assert_defeq::<NatFn::App<SquareFn, Three>, Nine>();
}

#[test]
fn generic_combinators_replace_hardcoded_traversals() {
    assert_defeq::<IncList, ExpectedIncList>();
    assert_defeq::<DoubleVec, ExpectedDoubleVec>();
    assert_defeq::<SquareList, ExpectedSquareList>();
    assert_defeq::<TList::Length<TNat::AsType, IncList>, Three>();
    assert_defeq::<IncVec, ExpectedIncVec>();
}

#[test]
fn runtime_reification() {
    assert_eq!(reify_nat::<TNat::lit!(5)>(), 5);
}