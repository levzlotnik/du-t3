//! Integration tests for the recursion/GADT bug-fix suite.

du_t3::setup!();
use du_t3::std::{TNat, TVec};
use du_t3_ds_t2_fix_recursion_gadt::*;

type Zero = TNat::lit!(0);
type One = TNat::lit!(1);
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Four = TNat::lit!(4);
type Six = TNat::lit!(6);
type Seven = TNat::lit!(7);
type Nine = TNat::lit!(9);
type Ten = TNat::lit!(10);

type V3 = TVec::lit![TNat::AsType; Seven, TNat::lit!(8), Nine];
type Wrapped = Wrap::One<TNat::AsType, TNat::lit!(5)>;
type Five = TNat::lit!(5);
type Pair = MkPair<Two, Five>;

#[test]
fn recursion_and_compute_block_arith() {
    assert_defeq::<Half<Zero>, Zero>();
    assert_defeq::<Half<One>, Zero>();
    assert_defeq::<Half<Six>, Three>();
    assert_defeq::<Half<Seven>, Three>();
    assert_defeq::<SumTriple<Two, Three, Four>, Nine>();
    assert_defeq::<DoubleNat<Four>, TNat::lit!(8)>();
}

#[test]
fn gadts_attachments_and_defeq_indices() {
    assert_defeq::<NonEmptyHead<TNat::AsType, Two, V3>, Seven>();
    assert_defeq::<Wrap::Unwrap<TNat::AsType, Wrapped>, Five>();
    assert_eq!(vec_len_at_sum::<One, Two, V3>(), 3);
}

#[test]
fn pair_box_swap() {
    type Swapped = PairBox::Swap<Pair>;
    assert_defeq::<PairBox::Left<Swapped>, Five>();
    assert_defeq::<PairBox::Right<Swapped>, Two>();
}

#[test]
fn runtime_helpers_and_meter_dispatch() {
    assert_eq!(only_zero::<Zero>(), 0);
    assert_eq!(double_plus_usize::<Three, Four, Ten>(), 10);
    let m = Meter::Data::new(SimpleMeter(7));
    assert_eq!(read_and_consume(m), (7, 70));
}