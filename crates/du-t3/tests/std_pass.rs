//! Passing integration tests for the core non-Pi domains of `du_t3::std`,
//! compiled as a downstream crate that depends on the `du-t3` facade alone and
//! carries no crate-level `#![allow(...)]`.

#![cfg(feature = "std")]

du_t3::setup!();

use du_t3::std::{TBool, TFin, TNat, TOption, TOrdering, TPair, TResult};

type Zero = TNat::Zero;
type One = TNat::Succ<Zero>;
type Two = TNat::Succ<One>;
type Three = TNat::Succ<Two>;
type Four = TNat::Succ<Three>;
type Five = TNat::Succ<Four>;
type Six = TNat::Succ<Five>;

/// A `TPair<TNat, TNat>` witness holding `One` and `Two`.
struct Pair12Witness;
impl TPair::Interface<TNat::AsType, TNat::AsType> for Pair12Witness {
    type Fst = One;
    type Snd = Two;
}
type Pair12 = TPair::Data<TNat::AsType, TNat::AsType, Pair12Witness>;

/// Project the first component of a `TPair<TNat, TNat>` term `P`.
type FstOf<P> = TPair::Fst<TNat::AsType, TNat::AsType, P>;
/// Project the second component of a `TPair<TNat, TNat>` term `P`.
type SndOf<P> = TPair::Snd<TNat::AsType, TNat::AsType, P>;

/// Definitional equality assertion.
fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

#[test]
fn nat_literals() {
    type Lit0 = TNat::lit!(0);
    type Lit1 = TNat::lit!(1);
    type Lit4 = TNat::lit!(4);
    type Lit2 = TNat::lit!(2);
    assert_defeq::<Lit0, Zero>();
    assert_defeq::<Lit1, One>();
    assert_defeq::<Lit4, Four>();
    assert_defeq::<Lit2, TNat::Succ<TNat::Succ<TNat::Zero>>>();
}

#[test]
fn nat_arithmetic() {
    type Sum = TNat::Add<Two, Three>;
    type Product = TNat::Mul<Two, Three>;
    type Difference = TNat::Sub<Five, Two>;
    type Saturated = TNat::Sub<Two, Five>;
    type Predecessor = TNat::Pred<Three>;
    type Minimum = TNat::Min<Two, Five>;
    type Maximum = TNat::Max<Two, Five>;
    assert_defeq::<Sum, Five>();
    assert_defeq::<TNat::Add<Zero, Four>, Four>();
    assert_defeq::<TNat::Add<Four, Zero>, Four>();
    assert_defeq::<Product, Six>();
    assert_defeq::<TNat::Mul<Zero, Five>, Zero>();
    assert_defeq::<TNat::Mul<Three, One>, Three>();
    assert_defeq::<Difference, Three>();
    assert_defeq::<Saturated, Zero>();
    assert_defeq::<TNat::Sub<Three, Three>, Zero>();
    assert_defeq::<TNat::Sub<Three, Zero>, Three>();
    assert_defeq::<TNat::Sub<Zero, One>, Zero>();
    assert_defeq::<TNat::Pred<Zero>, Zero>();
    assert_defeq::<Predecessor, Two>();
    assert_defeq::<Minimum, Two>();
    assert_defeq::<TNat::Min<Five, Two>, Two>();
    assert_defeq::<TNat::Min<Three, Three>, Three>();
    assert_defeq::<TNat::Min<Zero, Two>, Zero>();
    assert_defeq::<Maximum, Five>();
    assert_defeq::<TNat::Max<Five, Two>, Five>();
    assert_defeq::<TNat::Max<Zero, Zero>, Zero>();

    /// `Zero` is a left identity of addition, for every natural number.
    fn add_zero_left<A: TNat::Value>() {
        assert_defeq::<TNat::Add<Zero, A>, A>();
    }
    add_zero_left::<Three>();
}

#[test]
fn nat_comparisons() {
    type CmpEE = TNat::Cmp<Two, Two>;
    type CmpLT = TNat::Cmp<One, Three>;
    type CmpGT = TNat::Cmp<Three, Two>;
    assert_defeq::<TNat::Cmp<Zero, Zero>, TOrdering::Equal>();
    assert_defeq::<CmpEE, TOrdering::Equal>();
    assert_defeq::<TNat::Cmp<Zero, One>, TOrdering::Less>();
    assert_defeq::<CmpLT, TOrdering::Less>();
    assert_defeq::<TNat::Cmp<One, Zero>, TOrdering::Greater>();
    assert_defeq::<CmpGT, TOrdering::Greater>();

    type EqTT = TNat::EqNat<Two, Two>;
    type EqTF = TNat::EqNat<Two, Three>;
    assert_defeq::<EqTT, TBool::True>();
    assert_defeq::<TNat::EqNat<Zero, Zero>, TBool::True>();
    assert_defeq::<EqTF, TBool::False>();
    assert_defeq::<TNat::EqNat<Zero, One>, TBool::False>();

    type Lt12 = TNat::Lt<One, Two>;
    type Lt22 = TNat::Lt<Two, Two>;
    assert_defeq::<Lt12, TBool::True>();
    assert_defeq::<TNat::Lt<Zero, Five>, TBool::True>();
    assert_defeq::<Lt22, TBool::False>();
    assert_defeq::<TNat::Lt<Three, Two>, TBool::False>();

    type Le12 = TNat::Le<One, Two>;
    type Le32 = TNat::Le<Three, Two>;
    assert_defeq::<Le12, TBool::True>();
    assert_defeq::<TNat::Le<Two, Two>, TBool::True>();
    assert_defeq::<TNat::Le<Zero, Zero>, TBool::True>();
    assert_defeq::<Le32, TBool::False>();
}

#[test]
fn bool_operations() {
    type NotT = TBool::Not<TBool::True>;
    type NotF = TBool::Not<TBool::False>;
    assert_defeq::<NotT, TBool::False>();
    assert_defeq::<NotF, TBool::True>();

    type AndTT = TBool::And<TBool::True, TBool::True>;
    type AndTF = TBool::And<TBool::True, TBool::False>;
    type AndFT = TBool::And<TBool::False, TBool::True>;
    type AndFF = TBool::And<TBool::False, TBool::False>;
    assert_defeq::<AndTT, TBool::True>();
    assert_defeq::<AndTF, TBool::False>();
    assert_defeq::<AndFT, TBool::False>();
    assert_defeq::<AndFF, TBool::False>();

    type OrTF = TBool::Or<TBool::True, TBool::False>;
    type OrFT = TBool::Or<TBool::False, TBool::True>;
    type OrFF = TBool::Or<TBool::False, TBool::False>;
    assert_defeq::<OrTF, TBool::True>();
    assert_defeq::<OrFT, TBool::True>();
    assert_defeq::<OrFF, TBool::False>();
    assert_defeq::<TBool::Or<TBool::True, TBool::True>, TBool::True>();

    type IfT = TBool::If<TNat::AsType, TBool::True, One, Two>;
    type IfF = TBool::If<TNat::AsType, TBool::False, One, Two>;
    type IfBool = TBool::If<TBool::AsType, TBool::True, TBool::False, TBool::True>;
    assert_defeq::<IfT, One>();
    assert_defeq::<IfF, Two>();
    assert_defeq::<IfBool, TBool::False>();

    /// The conditional on `True` produces a term of its branch type for any
    /// branches.
    fn if_true_is_well_typed<T: Type, X: OfType<T>, Y: OfType<T>>()
    where
        TBool::If<T, TBool::True, X, Y>: OfType<T>,
    {
    }
    if_true_is_well_typed::<TNat::AsType, One, Two>();

    type IfTypeT = TBool::IfType<TBool::True, TNat::AsType, TBool::AsType>;
    type IfTypeF = TBool::IfType<TBool::False, TNat::AsType, TBool::AsType>;
    assert_defeq::<IfTypeT, TNat::AsType>();
    assert_defeq::<IfTypeF, TBool::AsType>();
}

#[test]
fn ordering_operations() {
    type IsLessL = TOrdering::IsLess<TOrdering::Less>;
    type IsLessE = TOrdering::IsLess<TOrdering::Equal>;
    type IsLessG = TOrdering::IsLess<TOrdering::Greater>;
    assert_defeq::<IsLessL, TBool::True>();
    assert_defeq::<IsLessE, TBool::False>();
    assert_defeq::<IsLessG, TBool::False>();

    type IsEqualL = TOrdering::IsEqual<TOrdering::Less>;
    type IsEqualE = TOrdering::IsEqual<TOrdering::Equal>;
    type IsEqualG = TOrdering::IsEqual<TOrdering::Greater>;
    assert_defeq::<IsEqualL, TBool::False>();
    assert_defeq::<IsEqualE, TBool::True>();
    assert_defeq::<IsEqualG, TBool::False>();

    type IsGreaterL = TOrdering::IsGreater<TOrdering::Less>;
    type IsGreaterE = TOrdering::IsGreater<TOrdering::Equal>;
    type IsGreaterG = TOrdering::IsGreater<TOrdering::Greater>;
    assert_defeq::<IsGreaterL, TBool::False>();
    assert_defeq::<IsGreaterE, TBool::False>();
    assert_defeq::<IsGreaterG, TBool::True>();

    type ReverseL = TOrdering::Reverse<TOrdering::Less>;
    type ReverseE = TOrdering::Reverse<TOrdering::Equal>;
    type ReverseG = TOrdering::Reverse<TOrdering::Greater>;
    assert_defeq::<ReverseL, TOrdering::Greater>();
    assert_defeq::<ReverseE, TOrdering::Equal>();
    assert_defeq::<ReverseG, TOrdering::Less>();

    /// Reversing a comparison is comparing the other way round.
    type ReversedLT = TOrdering::Reverse<TNat::Cmp<One, Three>>;
    type ReversedGT = TOrdering::Reverse<TNat::Cmp<Three, One>>;
    type ReversedEQ = TOrdering::Reverse<TNat::Cmp<Two, Two>>;
    assert_defeq::<ReversedLT, TNat::Cmp<Three, One>>();
    assert_defeq::<ReversedGT, TNat::Cmp<One, Three>>();
    assert_defeq::<ReversedEQ, TNat::Cmp<Two, Two>>();
}

#[test]
fn fin_literals() {
    fn check_fin5<I: TFin::Value<N = Five>>() {}
    check_fin5::<TFin::lit!(0 below 5)>();
    check_fin5::<TFin::lit!(1 below 5)>();
    check_fin5::<TFin::lit!(2 below 5)>();
    check_fin5::<TFin::lit!(4 below 5)>();

    fn check_fin1<I: TFin::Value<N = One>>() {}
    check_fin1::<TFin::lit!(0 below 1)>();

    type FirstOfOne = TFin::lit!(0 below 1);
    type FirstOfThree = TFin::lit!(0 below 3);
    type ThirdOfFive = TFin::lit!(2 below 5);
    assert_defeq::<FirstOfOne, TFin::FZero<Zero>>();
    assert_defeq::<FirstOfThree, TFin::FZero<Two>>();
    assert_defeq::<ThirdOfFive, TFin::FSucc<TFin::FSucc<TFin::FZero<Two>>>>();

    /// Every index of `TFin<3>` checks against the same bound.
    fn check_fin3<I: TFin::Value<N = Three>>() {}
    check_fin3::<TFin::lit!(0 below 3)>();
    check_fin3::<TFin::lit!(1 below 3)>();
    check_fin3::<TFin::lit!(2 below 3)>();
}

#[test]
fn option_operations() {
    type Some2 = TOption::Some<TNat::AsType, Two>;
    type None = TOption::None<TNat::AsType>;

    type IsSome2 = TOption::IsSome<TNat::AsType, Some2>;
    type IsNone = TOption::IsSome<TNat::AsType, None>;
    assert_defeq::<IsSome2, TBool::True>();
    assert_defeq::<IsNone, TBool::False>();

    type UnwrappedSome = TOption::UnwrapOr<TNat::AsType, Some2, Five>;
    type UnwrappedNone = TOption::UnwrapOr<TNat::AsType, None, Five>;
    assert_defeq::<UnwrappedSome, Two>();
    assert_defeq::<UnwrappedNone, Five>();
}

#[test]
fn result_operations() {
    type E = TBool::AsType;
    type Ok2 = TResult::Ok<TNat::AsType, E, Two>;
    type ErrF = TResult::Err<TNat::AsType, E, TBool::False>;

    type IsOk2 = TResult::IsOk<TNat::AsType, E, Ok2>;
    type IsErrF = TResult::IsOk<TNat::AsType, E, ErrF>;
    assert_defeq::<IsOk2, TBool::True>();
    assert_defeq::<IsErrF, TBool::False>();
}

#[test]
fn pair_swap() {
    assert_defeq::<FstOf<Pair12>, One>();
    assert_defeq::<SndOf<Pair12>, Two>();

    type Swapped = TPair::Swap<TNat::AsType, TNat::AsType, Pair12>;
    assert_defeq::<FstOf<Swapped>, Two>();
    assert_defeq::<SndOf<Swapped>, One>();

    type RoundTrip = TPair::Swap<TNat::AsType, TNat::AsType, Swapped>;
    assert_defeq::<FstOf<RoundTrip>, One>();
    assert_defeq::<SndOf<RoundTrip>, Two>();
}
