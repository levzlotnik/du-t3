//! Passing integration tests for the core domains of `du_t3::std`, compiled as
//! a downstream crate that depends on the `du-t3` facade alone and carries no
//! crate-level `#![allow(...)]`.
//!
//! Every operation of `TBool` (`Not`, `And`, `Or`, `If`, `IfType`),
//! `TOrdering` (`IsLess`, `IsEqual`, `IsGreater`, `Reverse`), `TNat` (`lit!`,
//! `Add`, `Mul`, `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`),
//! `TFin` (`lit!`), `TOption` (`IsSome`, `Map`, `UnwrapOr`), `TResult` (`IsOk`,
//! `Map`, `MapErr`), and `TPair` (`Swap`) is checked with `AssertEq` through
//! `du_t3::std::...`. The `Map` operations take their function at the shared
//! `TFn` signature; the terms implementing it are written in plain Rust, since
//! a `zfn as TFn` implementation would have to be generic in both types. Pairs
//! are compared through their projections: two `zstruct` terms built from
//! different witnesses are distinct types even when their fields agree.

du_t3::setup!();

use du_t3::std::{TBool, TFin, TFn, TNat, TOption, TOrdering, TPair, TResult};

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

/// A `TFn<TNat, TNat>` term doubling its argument. Like any direct call in
/// plain Rust, `TNat::Add::Call<X, X>` brings its callee obligation along.
struct Double;
impl TFn::Interface<TNat::AsType, TNat::AsType> for Double {}
impl<X: TNat::AsTrait> TFn::Eval<TNat::AsType, TNat::AsType, X> for Double
where
    TNat::Add::Body: TNat::Add::Eval<X, X>,
{
    type Out = TNat::Add::Call<X, X>;
}
type DoubleFn = TFn::Lambda<TNat::AsType, TNat::AsType, Double>;

/// A `TFn<TNat, TNat>` term taking the successor of its argument.
struct Succ;
impl TFn::Interface<TNat::AsType, TNat::AsType> for Succ {}
impl<X: TNat::AsTrait> TFn::Eval<TNat::AsType, TNat::AsType, X> for Succ {
    type Out = TNat::Succ<X>;
}
type SuccFn = TFn::Lambda<TNat::AsType, TNat::AsType, Succ>;

/// A `TFn<TNat, TBool>` term telling whether its argument is `Zero`.
struct IsZero;
impl TFn::Interface<TNat::AsType, TBool::AsType> for IsZero {}
impl<X: TNat::AsTrait> TFn::Eval<TNat::AsType, TBool::AsType, X> for IsZero
where
    TNat::EqNat::Body: TNat::EqNat::Eval<X, TNat::Zero>,
{
    type Out = TNat::EqNat::Call<X, TNat::Zero>;
}
type IsZeroFn = TFn::Lambda<TNat::AsType, TBool::AsType, IsZero>;

/// A `TFn<TBool, TBool>` term negating its argument.
struct Negate;
impl TFn::Interface<TBool::AsType, TBool::AsType> for Negate {}
impl<X: TBool::AsTrait> TFn::Eval<TBool::AsType, TBool::AsType, X> for Negate
where
    TBool::Not::Body: TBool::Not::Eval<X>,
{
    type Out = TBool::Not::Call<X>;
}
type NegateFn = TFn::Lambda<TBool::AsType, TBool::AsType, Negate>;

/// A `TFn<TBool, TNat>` term mapping any Boolean to `Zero`.
struct ToZero;
impl TFn::Interface<TBool::AsType, TNat::AsType> for ToZero {}
impl<X: TBool::AsTrait> TFn::Eval<TBool::AsType, TNat::AsType, X> for ToZero {
    type Out = TNat::Zero;
}
type ToZeroFn = TFn::Lambda<TBool::AsType, TNat::AsType, ToZero>;

/// Definitional equality assertion.
fn assert_defeq<L: AssertEq<R>, R>() {}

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
    type Sum = TNat::Add::Call<Two, Three>;
    type Product = TNat::Mul::Call<Two, Three>;
    type Difference = TNat::Sub::Call<Five, Two>;
    type Saturated = TNat::Sub::Call<Two, Five>;
    type Predecessor = TNat::Pred::Call<Three>;
    type Minimum = TNat::Min::Call<Two, Five>;
    type Maximum = TNat::Max::Call<Two, Five>;
    assert_defeq::<Sum, Five>();
    assert_defeq::<TNat::Add::Call<Zero, Four>, Four>();
    assert_defeq::<TNat::Add::Call<Four, Zero>, Four>();
    assert_defeq::<Product, Six>();
    assert_defeq::<TNat::Mul::Call<Zero, Five>, Zero>();
    assert_defeq::<TNat::Mul::Call<Three, One>, Three>();
    assert_defeq::<Difference, Three>();
    assert_defeq::<Saturated, Zero>();
    assert_defeq::<TNat::Sub::Call<Three, Three>, Zero>();
    assert_defeq::<TNat::Sub::Call<Three, Zero>, Three>();
    assert_defeq::<TNat::Sub::Call<Zero, One>, Zero>();
    assert_defeq::<TNat::Pred::Call<Zero>, Zero>();
    assert_defeq::<Predecessor, Two>();
    assert_defeq::<Minimum, Two>();
    assert_defeq::<TNat::Min::Call<Five, Two>, Two>();
    assert_defeq::<TNat::Min::Call<Three, Three>, Three>();
    assert_defeq::<TNat::Min::Call<Zero, Two>, Zero>();
    assert_defeq::<Maximum, Five>();
    assert_defeq::<TNat::Max::Call<Five, Two>, Five>();
    assert_defeq::<TNat::Max::Call<Zero, Zero>, Zero>();

    /// `Zero` is a left identity of addition, for every natural number.
    fn add_zero_left<A: TNat::AsTrait>() where TNat::Add::Call<Zero, A>: AssertEq<A> {}
    add_zero_left::<Three>();
}

#[test]
fn nat_comparisons() {
    type CmpEE = TNat::Cmp::Call<Two, Two>;
    type CmpLT = TNat::Cmp::Call<One, Three>;
    type CmpGT = TNat::Cmp::Call<Three, Two>;
    assert_defeq::<TNat::Cmp::Call<Zero, Zero>, TOrdering::Equal>();
    assert_defeq::<CmpEE, TOrdering::Equal>();
    assert_defeq::<TNat::Cmp::Call<Zero, One>, TOrdering::Less>();
    assert_defeq::<CmpLT, TOrdering::Less>();
    assert_defeq::<TNat::Cmp::Call<One, Zero>, TOrdering::Greater>();
    assert_defeq::<CmpGT, TOrdering::Greater>();

    type EqTT = TNat::EqNat::Call<Two, Two>;
    type EqTF = TNat::EqNat::Call<Two, Three>;
    assert_defeq::<EqTT, TBool::True>();
    assert_defeq::<TNat::EqNat::Call<Zero, Zero>, TBool::True>();
    assert_defeq::<EqTF, TBool::False>();
    assert_defeq::<TNat::EqNat::Call<Zero, One>, TBool::False>();

    type Lt12 = TNat::Lt::Call<One, Two>;
    type Lt22 = TNat::Lt::Call<Two, Two>;
    assert_defeq::<Lt12, TBool::True>();
    assert_defeq::<TNat::Lt::Call<Zero, Five>, TBool::True>();
    assert_defeq::<Lt22, TBool::False>();
    assert_defeq::<TNat::Lt::Call<Three, Two>, TBool::False>();

    type Le12 = TNat::Le::Call<One, Two>;
    type Le32 = TNat::Le::Call<Three, Two>;
    assert_defeq::<Le12, TBool::True>();
    assert_defeq::<TNat::Le::Call<Two, Two>, TBool::True>();
    assert_defeq::<TNat::Le::Call<Zero, Zero>, TBool::True>();
    assert_defeq::<Le32, TBool::False>();
}

#[test]
fn bool_operations() {
    type NotT = TBool::Not::Call<TBool::True>;
    type NotF = TBool::Not::Call<TBool::False>;
    assert_defeq::<NotT, TBool::False>();
    assert_defeq::<NotF, TBool::True>();

    type AndTT = TBool::And::Call<TBool::True, TBool::True>;
    type AndTF = TBool::And::Call<TBool::True, TBool::False>;
    type AndFT = TBool::And::Call<TBool::False, TBool::True>;
    type AndFF = TBool::And::Call<TBool::False, TBool::False>;
    assert_defeq::<AndTT, TBool::True>();
    assert_defeq::<AndTF, TBool::False>();
    assert_defeq::<AndFT, TBool::False>();
    assert_defeq::<AndFF, TBool::False>();

    type OrTF = TBool::Or::Call<TBool::True, TBool::False>;
    type OrFT = TBool::Or::Call<TBool::False, TBool::True>;
    type OrFF = TBool::Or::Call<TBool::False, TBool::False>;
    assert_defeq::<OrTF, TBool::True>();
    assert_defeq::<OrFT, TBool::True>();
    assert_defeq::<OrFF, TBool::False>();
    assert_defeq::<TBool::Or::Call<TBool::True, TBool::True>, TBool::True>();

    type IfT = TBool::If::Call<TNat::AsType, TBool::True, One, Two>;
    type IfF = TBool::If::Call<TNat::AsType, TBool::False, One, Two>;
    type IfBool = TBool::If::Call<TBool::AsType, TBool::True, TBool::False, TBool::True>;
    assert_defeq::<IfT, One>();
    assert_defeq::<IfF, Two>();
    assert_defeq::<IfBool, TBool::False>();

    /// The conditional on `True` produces a term of its branch type for any
    /// branches.
    fn if_true_is_well_typed<T: Type, X: TypeCheck<T>, Y: TypeCheck<T>>()
    where
        TBool::If::Call<T, TBool::True, X, Y>: TypeCheck<T>,
    {
    }
    if_true_is_well_typed::<TNat::AsType, One, Two>();

    type IfTypeT = TBool::IfType::Call<TBool::True, TNat::AsType, TBool::AsType>;
    type IfTypeF = TBool::IfType::Call<TBool::False, TNat::AsType, TBool::AsType>;
    assert_defeq::<IfTypeT, TNat::AsType>();
    assert_defeq::<IfTypeF, TBool::AsType>();
}

#[test]
fn ordering_operations() {
    type IsLessL = TOrdering::IsLess::Call<TOrdering::Less>;
    type IsLessE = TOrdering::IsLess::Call<TOrdering::Equal>;
    type IsLessG = TOrdering::IsLess::Call<TOrdering::Greater>;
    assert_defeq::<IsLessL, TBool::True>();
    assert_defeq::<IsLessE, TBool::False>();
    assert_defeq::<IsLessG, TBool::False>();

    type IsEqualL = TOrdering::IsEqual::Call<TOrdering::Less>;
    type IsEqualE = TOrdering::IsEqual::Call<TOrdering::Equal>;
    type IsEqualG = TOrdering::IsEqual::Call<TOrdering::Greater>;
    assert_defeq::<IsEqualL, TBool::False>();
    assert_defeq::<IsEqualE, TBool::True>();
    assert_defeq::<IsEqualG, TBool::False>();

    type IsGreaterL = TOrdering::IsGreater::Call<TOrdering::Less>;
    type IsGreaterE = TOrdering::IsGreater::Call<TOrdering::Equal>;
    type IsGreaterG = TOrdering::IsGreater::Call<TOrdering::Greater>;
    assert_defeq::<IsGreaterL, TBool::False>();
    assert_defeq::<IsGreaterE, TBool::False>();
    assert_defeq::<IsGreaterG, TBool::True>();

    type ReverseL = TOrdering::Reverse::Call<TOrdering::Less>;
    type ReverseE = TOrdering::Reverse::Call<TOrdering::Equal>;
    type ReverseG = TOrdering::Reverse::Call<TOrdering::Greater>;
    assert_defeq::<ReverseL, TOrdering::Greater>();
    assert_defeq::<ReverseE, TOrdering::Equal>();
    assert_defeq::<ReverseG, TOrdering::Less>();

    /// Reversing a comparison is comparing the other way round.
    type ReversedLT = TOrdering::Reverse::Call<TNat::Cmp::Call<One, Three>>;
    type ReversedGT = TOrdering::Reverse::Call<TNat::Cmp::Call<Three, One>>;
    type ReversedEQ = TOrdering::Reverse::Call<TNat::Cmp::Call<Two, Two>>;
    assert_defeq::<ReversedLT, TNat::Cmp::Call<Three, One>>();
    assert_defeq::<ReversedGT, TNat::Cmp::Call<One, Three>>();
    assert_defeq::<ReversedEQ, TNat::Cmp::Call<Two, Two>>();
}

#[test]
fn fin_literals() {
    fn check_fin5<I: TFin::AsTrait<N = Five>>() {}
    check_fin5::<TFin::lit!(0 below 5)>();
    check_fin5::<TFin::lit!(1 below 5)>();
    check_fin5::<TFin::lit!(2 below 5)>();
    check_fin5::<TFin::lit!(4 below 5)>();

    fn check_fin1<I: TFin::AsTrait<N = One>>() {}
    check_fin1::<TFin::lit!(0 below 1)>();

    type FirstOfOne = TFin::lit!(0 below 1);
    type FirstOfThree = TFin::lit!(0 below 3);
    type ThirdOfFive = TFin::lit!(2 below 5);
    assert_defeq::<FirstOfOne, TFin::FZero<Zero>>();
    assert_defeq::<FirstOfThree, TFin::FZero<Two>>();
    assert_defeq::<ThirdOfFive, TFin::FSucc<TFin::FSucc<TFin::FZero<Two>>>>();

    /// Every index of `TFin<3>` checks against the same bound.
    fn check_fin3<I: TFin::AsTrait<N = Three>>() {}
    check_fin3::<TFin::lit!(0 below 3)>();
    check_fin3::<TFin::lit!(1 below 3)>();
    check_fin3::<TFin::lit!(2 below 3)>();
}

#[test]
fn option_operations() {
    type Some2 = TOption::Some<TNat::AsType, Two>;
    type None = TOption::None<TNat::AsType>;
    type SomeTrue = TOption::Some<TBool::AsType, TBool::True>;
    type Some4 = TOption::Some<TNat::AsType, Four>;
    type SomeFalse = TOption::Some<TBool::AsType, TBool::False>;

    type IsSome2 = TOption::IsSome::Call<TNat::AsType, Some2>;
    type IsNone = TOption::IsSome::Call<TNat::AsType, None>;
    assert_defeq::<IsSome2, TBool::True>();
    assert_defeq::<IsNone, TBool::False>();

    type MappedSome = TOption::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, Some2>;
    type MappedNone = TOption::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, None>;
    type MappedTrue = TOption::Map::Call<TBool::AsType, TBool::AsType, NegateFn, SomeTrue>;
    assert_defeq::<MappedSome, Some4>();
    assert_defeq::<MappedNone, None>();
    assert_defeq::<MappedTrue, SomeFalse>();

    type UnwrappedSome = TOption::UnwrapOr::Call<TNat::AsType, Some2, Five>;
    type UnwrappedNone = TOption::UnwrapOr::Call<TNat::AsType, None, Five>;
    assert_defeq::<UnwrappedSome, Two>();
    assert_defeq::<UnwrappedNone, Five>();

    /// Mapping a function over `None` is `None`, for every element type.
    fn map_none_is_none<T: Type, U: Type, F: TFn::AsTrait<T, U>>()
    where
        TOption::Map::Call<T, U, F, TOption::None<T>>: AssertEq<TOption::None<U>>,
    {
    }
    map_none_is_none::<TNat::AsType, TBool::AsType, IsZeroFn>();
}

#[test]
fn result_operations() {
    type E = TBool::AsType;
    type Ok2 = TResult::Ok<TNat::AsType, E, Two>;
    type ErrF = TResult::Err<TNat::AsType, E, TBool::False>;

    type IsOk2 = TResult::IsOk::Call<TNat::AsType, E, Ok2>;
    type IsErrF = TResult::IsOk::Call<TNat::AsType, E, ErrF>;
    assert_defeq::<IsOk2, TBool::True>();
    assert_defeq::<IsErrF, TBool::False>();

    type MappedOk = TResult::Map::Call<TNat::AsType, E, TNat::AsType, SuccFn, Ok2>;
    type MappedErr = TResult::Map::Call<TNat::AsType, E, TNat::AsType, SuccFn, ErrF>;
    assert_defeq::<MappedOk, TResult::Ok<TNat::AsType, E, Three>>();
    assert_defeq::<MappedErr, TResult::Err<TNat::AsType, E, TBool::False>>();

    type RemappedErr = TResult::MapErr::Call<TNat::AsType, E, TNat::AsType, ToZeroFn, ErrF>;
    type KeptOk = TResult::MapErr::Call<TNat::AsType, E, TNat::AsType, ToZeroFn, Ok2>;
    assert_defeq::<RemappedErr, TResult::Err<TNat::AsType, TNat::AsType, Zero>>();
    assert_defeq::<KeptOk, TResult::Ok<TNat::AsType, TNat::AsType, Two>>();
}

#[test]
fn pair_swap() {
    assert_defeq::<FstOf<Pair12>, One>();
    assert_defeq::<SndOf<Pair12>, Two>();

    type Swapped = TPair::Swap::Call<TNat::AsType, TNat::AsType, Pair12>;
    assert_defeq::<FstOf<Swapped>, Two>();
    assert_defeq::<SndOf<Swapped>, One>();

    type RoundTrip = TPair::Swap::Call<TNat::AsType, TNat::AsType, Swapped>;
    assert_defeq::<FstOf<RoundTrip>, One>();
    assert_defeq::<SndOf<RoundTrip>, Two>();
}
