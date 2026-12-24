//! Integration tests for Tier-2 Eval B6 (`b6_fix_suite`).

du_t3::setup!();
use du_t3::std::{TNat, TVec};
use du_t3_eval_b6_fix_suite::*;

#[test]
fn recursion_and_compute_block_arith() {
    assert_defeq::<Half<TNat::lit!(0)>, TNat::lit!(0)>();
    assert_defeq::<Half<TNat::lit!(1)>, TNat::lit!(0)>();
    assert_defeq::<Half<TNat::lit!(6)>, TNat::lit!(3)>();
    assert_defeq::<Half<TNat::lit!(7)>, TNat::lit!(3)>();
    assert_defeq::<SumTriple<TNat::lit!(2), TNat::lit!(3), TNat::lit!(4)>, TNat::lit!(9)>();
}

#[test]
fn gadts_attachments_and_defeq_indices() {
    type V3 = TVec::lit![TNat::AsType; TNat::lit!(7), TNat::lit!(8), TNat::lit!(9)];
    assert_defeq::<NonEmptyHead<TNat::AsType, TNat::lit!(2), V3>, TNat::lit!(7)>();

    type W = Wrap::One<TNat::AsType, TNat::lit!(5)>;
    assert_defeq::<Wrap::Unwrap<TNat::AsType, W>, TNat::lit!(5)>();

    assert_eq!(vec_len_at_sum::<TNat::lit!(1), TNat::lit!(2), V3>(), 3);
}

du_t3::program! {
    zfn MkPair<A: TNat::Value, B: TNat::Value>: PairBox::Value {
        PairBox::Value {
            type Left = A;
            type Right = B;
        }
    }
}

#[test]
fn pair_box_swap() {
    type Swapped = PairBox::Swap<MkPair<TNat::lit!(2), TNat::lit!(5)>>;
    assert_defeq::<PairBox::Left<Swapped>, TNat::lit!(5)>();
    assert_defeq::<PairBox::Right<Swapped>, TNat::lit!(2)>();
}

#[test]
fn runtime_double_plus_and_meter_dispatch() {
    assert_eq!(double_plus_usize::<TNat::lit!(3), TNat::lit!(4)>(), 10);
    let m = Meter::Data::new(SimpleMeter(7));
    assert_eq!(read_and_consume(m), (7, 70));
}
