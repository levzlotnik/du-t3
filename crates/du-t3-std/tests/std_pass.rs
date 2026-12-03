//! Passing integration tests for the core domains of `du_t3::std`, compiled as
//! a downstream crate that depends on the `du-t3` facade alone and carries no
//! crate-level `#![allow(...)]`.
//!
//! Every operation of `Bool` (`Not`, `And`, `Or`, `If`, `IfType`), `Ordering`
//! (`IsLess`, `IsEqual`, `IsGreater`, `Reverse`), `Nat` (`lit!`, `Add`, `Mul`,
//! `Sub`, `Pred`, `Cmp`, `EqNat`, `Lt`, `Le`, `Min`, `Max`), `Fin` (`lit!`),
//! `Option` (`IsSome`, `Map`, `UnwrapOr`), `Result` (`IsOk`, `Map`, `MapErr`),
//! and `Pair` (`Swap`) is checked with `AssertEq` through `du_t3::std::...`.
//! The `Map` operations take their function at the shared `Fn1` signature; the
//! terms implementing it are written in plain Rust, since a `zfn as Fn1`
//! implementation would have to be generic in both types. Pairs are compared
//! through their projections: two `zstruct` terms built from different
//! witnesses are distinct types even when their fields agree.

du_t3::setup!();

use du_t3::std::{Bool, Fin, Fn1, Nat, Option, Ordering, Pair, Result};

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type Three = Nat::Succ<Two>;
type Four = Nat::Succ<Three>;
type Five = Nat::Succ<Four>;
type Six = Nat::Succ<Five>;

/// A `Pair<Nat, Nat>` witness holding `One` and `Two`.
struct Pair12Witness;
impl Pair::Interface<Nat::AsType, Nat::AsType> for Pair12Witness {
    type Fst = One;
    type Snd = Two;
}
type Pair12 = Pair::Data<Nat::AsType, Nat::AsType, Pair12Witness>;

/// Project the first component of a `Pair<Nat, Nat>` term `P`.
type FstOf<P> = Pair::Fst<Nat::AsType, Nat::AsType, P>;
/// Project the second component of a `Pair<Nat, Nat>` term `P`.
type SndOf<P> = Pair::Snd<Nat::AsType, Nat::AsType, P>;

/// A `Fn1<Nat, Nat>` term doubling its argument. Like any direct call in
/// plain Rust, `Nat::Add::Call<X, X>` brings its callee obligation along.
struct Double;
impl Fn1::Interface<Nat::AsType, Nat::AsType> for Double {}
impl<X: Nat::AsTrait> Fn1::Eval<Nat::AsType, Nat::AsType, X> for Double
where
    Nat::Add::Body: Nat::Add::Eval<X, X>,
{
    type Out = Nat::Add::Call<X, X>;
}
type DoubleFn = Fn1::Lambda<Nat::AsType, Nat::AsType, Double>;

/// A `Fn1<Nat, Nat>` term taking the successor of its argument.
struct Succ;
impl Fn1::Interface<Nat::AsType, Nat::AsType> for Succ {}
impl<X: Nat::AsTrait> Fn1::Eval<Nat::AsType, Nat::AsType, X> for Succ {
    type Out = Nat::Succ<X>;
}
type SuccFn = Fn1::Lambda<Nat::AsType, Nat::AsType, Succ>;

/// A `Fn1<Nat, Bool>` term telling whether its argument is `Zero`.
struct IsZero;
impl Fn1::Interface<Nat::AsType, Bool::AsType> for IsZero {}
impl<X: Nat::AsTrait> Fn1::Eval<Nat::AsType, Bool::AsType, X> for IsZero
where
    Nat::EqNat::Body: Nat::EqNat::Eval<X, Nat::Zero>,
{
    type Out = Nat::EqNat::Call<X, Nat::Zero>;
}
type IsZeroFn = Fn1::Lambda<Nat::AsType, Bool::AsType, IsZero>;

/// A `Fn1<Bool, Bool>` term negating its argument.
struct Negate;
impl Fn1::Interface<Bool::AsType, Bool::AsType> for Negate {}
impl<X: Bool::AsTrait> Fn1::Eval<Bool::AsType, Bool::AsType, X> for Negate
where
    Bool::Not::Body: Bool::Not::Eval<X>,
{
    type Out = Bool::Not::Call<X>;
}
type NegateFn = Fn1::Lambda<Bool::AsType, Bool::AsType, Negate>;

/// A `Fn1<Bool, Nat>` term mapping any Boolean to `Zero`.
struct ToZero;
impl Fn1::Interface<Bool::AsType, Nat::AsType> for ToZero {}
impl<X: Bool::AsTrait> Fn1::Eval<Bool::AsType, Nat::AsType, X> for ToZero {
    type Out = Nat::Zero;
}
type ToZeroFn = Fn1::Lambda<Bool::AsType, Nat::AsType, ToZero>;

/// Definitional equality assertion.
fn assert_defeq<L: AssertEq<R>, R>() {}

#[test]
fn nat_literals() {
    type Lit0 = Nat::lit!(0);
    type Lit1 = Nat::lit!(1);
    type Lit4 = Nat::lit!(4);
    type Lit2 = Nat::lit!(2);
    assert_defeq::<Lit0, Zero>();
    assert_defeq::<Lit1, One>();
    assert_defeq::<Lit4, Four>();
    assert_defeq::<Lit2, Nat::Succ<Nat::Succ<Nat::Zero>>>();
}

#[test]
fn nat_arithmetic() {
    type Sum = Nat::Add::Call<Two, Three>;
    type Product = Nat::Mul::Call<Two, Three>;
    type Difference = Nat::Sub::Call<Five, Two>;
    type Saturated = Nat::Sub::Call<Two, Five>;
    type Predecessor = Nat::Pred::Call<Three>;
    type Minimum = Nat::Min::Call<Two, Five>;
    type Maximum = Nat::Max::Call<Two, Five>;
    assert_defeq::<Sum, Five>();
    assert_defeq::<Nat::Add::Call<Zero, Four>, Four>();
    assert_defeq::<Nat::Add::Call<Four, Zero>, Four>();
    assert_defeq::<Product, Six>();
    assert_defeq::<Nat::Mul::Call<Zero, Five>, Zero>();
    assert_defeq::<Nat::Mul::Call<Three, One>, Three>();
    assert_defeq::<Difference, Three>();
    assert_defeq::<Saturated, Zero>();
    assert_defeq::<Nat::Sub::Call<Three, Three>, Zero>();
    assert_defeq::<Nat::Sub::Call<Three, Zero>, Three>();
    assert_defeq::<Nat::Sub::Call<Zero, One>, Zero>();
    assert_defeq::<Nat::Pred::Call<Zero>, Zero>();
    assert_defeq::<Predecessor, Two>();
    assert_defeq::<Minimum, Two>();
    assert_defeq::<Nat::Min::Call<Five, Two>, Two>();
    assert_defeq::<Nat::Min::Call<Three, Three>, Three>();
    assert_defeq::<Nat::Min::Call<Zero, Two>, Zero>();
    assert_defeq::<Maximum, Five>();
    assert_defeq::<Nat::Max::Call<Five, Two>, Five>();
    assert_defeq::<Nat::Max::Call<Zero, Zero>, Zero>();

    /// `Zero` is a left identity of addition, for every natural number.
    fn add_zero_left<A: Nat::AsTrait>() where Nat::Add::Call<Zero, A>: AssertEq<A> {}
    add_zero_left::<Three>();
}

#[test]
fn nat_comparisons() {
    type CmpEE = Nat::Cmp::Call<Two, Two>;
    type CmpLT = Nat::Cmp::Call<One, Three>;
    type CmpGT = Nat::Cmp::Call<Three, Two>;
    assert_defeq::<Nat::Cmp::Call<Zero, Zero>, Ordering::Equal>();
    assert_defeq::<CmpEE, Ordering::Equal>();
    assert_defeq::<Nat::Cmp::Call<Zero, One>, Ordering::Less>();
    assert_defeq::<CmpLT, Ordering::Less>();
    assert_defeq::<Nat::Cmp::Call<One, Zero>, Ordering::Greater>();
    assert_defeq::<CmpGT, Ordering::Greater>();

    type EqTT = Nat::EqNat::Call<Two, Two>;
    type EqTF = Nat::EqNat::Call<Two, Three>;
    assert_defeq::<EqTT, Bool::True>();
    assert_defeq::<Nat::EqNat::Call<Zero, Zero>, Bool::True>();
    assert_defeq::<EqTF, Bool::False>();
    assert_defeq::<Nat::EqNat::Call<Zero, One>, Bool::False>();

    type Lt12 = Nat::Lt::Call<One, Two>;
    type Lt22 = Nat::Lt::Call<Two, Two>;
    assert_defeq::<Lt12, Bool::True>();
    assert_defeq::<Nat::Lt::Call<Zero, Five>, Bool::True>();
    assert_defeq::<Lt22, Bool::False>();
    assert_defeq::<Nat::Lt::Call<Three, Two>, Bool::False>();

    type Le12 = Nat::Le::Call<One, Two>;
    type Le32 = Nat::Le::Call<Three, Two>;
    assert_defeq::<Le12, Bool::True>();
    assert_defeq::<Nat::Le::Call<Two, Two>, Bool::True>();
    assert_defeq::<Nat::Le::Call<Zero, Zero>, Bool::True>();
    assert_defeq::<Le32, Bool::False>();
}

#[test]
fn bool_operations() {
    type NotT = Bool::Not::Call<Bool::True>;
    type NotF = Bool::Not::Call<Bool::False>;
    assert_defeq::<NotT, Bool::False>();
    assert_defeq::<NotF, Bool::True>();

    type AndTT = Bool::And::Call<Bool::True, Bool::True>;
    type AndTF = Bool::And::Call<Bool::True, Bool::False>;
    type AndFT = Bool::And::Call<Bool::False, Bool::True>;
    type AndFF = Bool::And::Call<Bool::False, Bool::False>;
    assert_defeq::<AndTT, Bool::True>();
    assert_defeq::<AndTF, Bool::False>();
    assert_defeq::<AndFT, Bool::False>();
    assert_defeq::<AndFF, Bool::False>();

    type OrTF = Bool::Or::Call<Bool::True, Bool::False>;
    type OrFT = Bool::Or::Call<Bool::False, Bool::True>;
    type OrFF = Bool::Or::Call<Bool::False, Bool::False>;
    assert_defeq::<OrTF, Bool::True>();
    assert_defeq::<OrFT, Bool::True>();
    assert_defeq::<OrFF, Bool::False>();
    assert_defeq::<Bool::Or::Call<Bool::True, Bool::True>, Bool::True>();

    type IfT = Bool::If::Call<Nat::AsType, Bool::True, One, Two>;
    type IfF = Bool::If::Call<Nat::AsType, Bool::False, One, Two>;
    type IfBool = Bool::If::Call<Bool::AsType, Bool::True, Bool::False, Bool::True>;
    assert_defeq::<IfT, One>();
    assert_defeq::<IfF, Two>();
    assert_defeq::<IfBool, Bool::False>();

    /// The conditional on `True` produces a term of its branch type for any
    /// branches.
    fn if_true_is_well_typed<T: Type, X: TypeCheck<T>, Y: TypeCheck<T>>()
    where
        Bool::If::Call<T, Bool::True, X, Y>: TypeCheck<T>,
    {
    }
    if_true_is_well_typed::<Nat::AsType, One, Two>();

    type IfTypeT = Bool::IfType::Call<Bool::True, Nat::AsType, Bool::AsType>;
    type IfTypeF = Bool::IfType::Call<Bool::False, Nat::AsType, Bool::AsType>;
    assert_defeq::<IfTypeT, Nat::AsType>();
    assert_defeq::<IfTypeF, Bool::AsType>();
}

#[test]
fn ordering_operations() {
    type IsLessL = Ordering::IsLess::Call<Ordering::Less>;
    type IsLessE = Ordering::IsLess::Call<Ordering::Equal>;
    type IsLessG = Ordering::IsLess::Call<Ordering::Greater>;
    assert_defeq::<IsLessL, Bool::True>();
    assert_defeq::<IsLessE, Bool::False>();
    assert_defeq::<IsLessG, Bool::False>();

    type IsEqualL = Ordering::IsEqual::Call<Ordering::Less>;
    type IsEqualE = Ordering::IsEqual::Call<Ordering::Equal>;
    type IsEqualG = Ordering::IsEqual::Call<Ordering::Greater>;
    assert_defeq::<IsEqualL, Bool::False>();
    assert_defeq::<IsEqualE, Bool::True>();
    assert_defeq::<IsEqualG, Bool::False>();

    type IsGreaterL = Ordering::IsGreater::Call<Ordering::Less>;
    type IsGreaterE = Ordering::IsGreater::Call<Ordering::Equal>;
    type IsGreaterG = Ordering::IsGreater::Call<Ordering::Greater>;
    assert_defeq::<IsGreaterL, Bool::False>();
    assert_defeq::<IsGreaterE, Bool::False>();
    assert_defeq::<IsGreaterG, Bool::True>();

    type ReverseL = Ordering::Reverse::Call<Ordering::Less>;
    type ReverseE = Ordering::Reverse::Call<Ordering::Equal>;
    type ReverseG = Ordering::Reverse::Call<Ordering::Greater>;
    assert_defeq::<ReverseL, Ordering::Greater>();
    assert_defeq::<ReverseE, Ordering::Equal>();
    assert_defeq::<ReverseG, Ordering::Less>();

    /// Reversing a comparison is comparing the other way round.
    type ReversedLT = Ordering::Reverse::Call<Nat::Cmp::Call<One, Three>>;
    type ReversedGT = Ordering::Reverse::Call<Nat::Cmp::Call<Three, One>>;
    type ReversedEQ = Ordering::Reverse::Call<Nat::Cmp::Call<Two, Two>>;
    assert_defeq::<ReversedLT, Nat::Cmp::Call<Three, One>>();
    assert_defeq::<ReversedGT, Nat::Cmp::Call<One, Three>>();
    assert_defeq::<ReversedEQ, Nat::Cmp::Call<Two, Two>>();
}

#[test]
fn fin_literals() {
    fn check_fin5<I: Fin::AsTrait<N = Five>>() {}
    check_fin5::<Fin::lit!(0 below 5)>();
    check_fin5::<Fin::lit!(1 below 5)>();
    check_fin5::<Fin::lit!(2 below 5)>();
    check_fin5::<Fin::lit!(4 below 5)>();

    fn check_fin1<I: Fin::AsTrait<N = One>>() {}
    check_fin1::<Fin::lit!(0 below 1)>();

    type FirstOfOne = Fin::lit!(0 below 1);
    type FirstOfThree = Fin::lit!(0 below 3);
    type ThirdOfFive = Fin::lit!(2 below 5);
    assert_defeq::<FirstOfOne, Fin::FZero<Zero>>();
    assert_defeq::<FirstOfThree, Fin::FZero<Two>>();
    assert_defeq::<ThirdOfFive, Fin::FSucc<Fin::FSucc<Fin::FZero<Two>>>>();

    /// Every index of `Fin<3>` checks against the same bound.
    fn check_fin3<I: Fin::AsTrait<N = Three>>() {}
    check_fin3::<Fin::lit!(0 below 3)>();
    check_fin3::<Fin::lit!(1 below 3)>();
    check_fin3::<Fin::lit!(2 below 3)>();
}

#[test]
fn option_operations() {
    type Some2 = Option::Some<Nat::AsType, Two>;
    type None = Option::None<Nat::AsType>;
    type SomeTrue = Option::Some<Bool::AsType, Bool::True>;
    type Some4 = Option::Some<Nat::AsType, Four>;
    type SomeFalse = Option::Some<Bool::AsType, Bool::False>;

    type IsSome2 = Option::IsSome::Call<Nat::AsType, Some2>;
    type IsNone = Option::IsSome::Call<Nat::AsType, None>;
    assert_defeq::<IsSome2, Bool::True>();
    assert_defeq::<IsNone, Bool::False>();

    type MappedSome = Option::Map::Call<Nat::AsType, Nat::AsType, DoubleFn, Some2>;
    type MappedNone = Option::Map::Call<Nat::AsType, Nat::AsType, DoubleFn, None>;
    type MappedTrue = Option::Map::Call<Bool::AsType, Bool::AsType, NegateFn, SomeTrue>;
    assert_defeq::<MappedSome, Some4>();
    assert_defeq::<MappedNone, None>();
    assert_defeq::<MappedTrue, SomeFalse>();

    type UnwrappedSome = Option::UnwrapOr::Call<Nat::AsType, Some2, Five>;
    type UnwrappedNone = Option::UnwrapOr::Call<Nat::AsType, None, Five>;
    assert_defeq::<UnwrappedSome, Two>();
    assert_defeq::<UnwrappedNone, Five>();

    /// Mapping a function over `None` is `None`, for every element type.
    fn map_none_is_none<T: Type, U: Type, F: Fn1::AsTrait<T, U>>()
    where
        Option::Map::Call<T, U, F, Option::None<T>>: AssertEq<Option::None<U>>,
    {
    }
    map_none_is_none::<Nat::AsType, Bool::AsType, IsZeroFn>();
}

#[test]
fn result_operations() {
    type E = Bool::AsType;
    type Ok2 = Result::Ok<Nat::AsType, E, Two>;
    type ErrF = Result::Err<Nat::AsType, E, Bool::False>;

    type IsOk2 = Result::IsOk::Call<Nat::AsType, E, Ok2>;
    type IsErrF = Result::IsOk::Call<Nat::AsType, E, ErrF>;
    assert_defeq::<IsOk2, Bool::True>();
    assert_defeq::<IsErrF, Bool::False>();

    type MappedOk = Result::Map::Call<Nat::AsType, E, Nat::AsType, SuccFn, Ok2>;
    type MappedErr = Result::Map::Call<Nat::AsType, E, Nat::AsType, SuccFn, ErrF>;
    assert_defeq::<MappedOk, Result::Ok<Nat::AsType, E, Three>>();
    assert_defeq::<MappedErr, Result::Err<Nat::AsType, E, Bool::False>>();

    type RemappedErr = Result::MapErr::Call<Nat::AsType, E, Nat::AsType, ToZeroFn, ErrF>;
    type KeptOk = Result::MapErr::Call<Nat::AsType, E, Nat::AsType, ToZeroFn, Ok2>;
    assert_defeq::<RemappedErr, Result::Err<Nat::AsType, Nat::AsType, Zero>>();
    assert_defeq::<KeptOk, Result::Ok<Nat::AsType, Nat::AsType, Two>>();
}

#[test]
fn pair_swap() {
    assert_defeq::<FstOf<Pair12>, One>();
    assert_defeq::<SndOf<Pair12>, Two>();

    type Swapped = Pair::Swap::Call<Nat::AsType, Nat::AsType, Pair12>;
    assert_defeq::<FstOf<Swapped>, Two>();
    assert_defeq::<SndOf<Swapped>, One>();

    type RoundTrip = Pair::Swap::Call<Nat::AsType, Nat::AsType, Swapped>;
    assert_defeq::<FstOf<RoundTrip>, One>();
    assert_defeq::<SndOf<RoundTrip>, Two>();
}
