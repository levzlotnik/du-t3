//! Passing integration tests for the collections of `du_t3::std` (`List` and
//! `Vec`), compiled as a downstream crate that depends on the `du-t3` facade
//! alone and carries no crate-level `#![allow(...)]`.
//!
//! Every operation is checked with `AssertEq` through `du_t3::std::...`:
//! `List` (`lit!`, `Append`, `Length`, `Map`, `Snoc`, `Reverse`) and `Vec`
//! (`lit!`, `Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`,
//! `Index`, including indexing elements 0, 1, and 2 of a three-element vector).
//! The `Map` operations take their function at the shared `Fn1` signature; the
//! terms implementing it are written in plain Rust, since a `zfn as Fn1`
//! implementation would have to be generic in both types. Literal results are
//! bound by type aliases first: rustc's parser rejects a type-level macro
//! invocation followed directly by `>` inside another type's generic
//! arguments, so `Vec<Vec::lit![T; a]>` does not parse while
//! `type V = Vec::lit![T; a]; Vec<V>` does.

du_t3::setup!();

use du_t3::std::{Bool, Fin, Fn1, List, Nat, Pair, Vec};

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type Three = Nat::Succ<Two>;
type Four = Nat::Succ<Three>;
type Five = Nat::Succ<Four>;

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

/// A `Fn1<Pair<Nat, Nat>, Nat>` term taking the first component.
struct First;
impl Fn1::Interface<Pair::AsType<Nat::AsType, Nat::AsType>, Nat::AsType> for First {}
impl<X: Pair::AsTrait<Nat::AsType, Nat::AsType>>
    Fn1::Eval<Pair::AsType<Nat::AsType, Nat::AsType>, Nat::AsType, X> for First
{
    type Out = X::Fst;
}
type FirstFn = Fn1::Lambda<Pair::AsType<Nat::AsType, Nat::AsType>, Nat::AsType, First>;

/// Definitional equality assertion.
fn assert_defeq<L: AssertEq<R>, R>() {}

#[test]
fn list_literals() {
    type NilNat = List::Nil<Nat::AsType>;
    type Empty = List::lit![Nat::AsType];
    type EmptySemi = List::lit![Nat::AsType;];
    type OneList = List::lit![Nat::AsType; One];
    type OneListTrailing = List::lit![Nat::AsType; One,];
    type List12 = List::lit![Nat::AsType; One, Two];
    type List123 = List::lit![Nat::AsType; One, Two, Three,];
    type List12Spelled = List::Cons<Nat::AsType, One, List::Cons<Nat::AsType, Two, NilNat>>;
    type List123Spelled = List::Cons<
        Nat::AsType,
        One,
        List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Three, NilNat>>,
    >;
    assert_defeq::<Empty, NilNat>();
    assert_defeq::<EmptySemi, NilNat>();
    assert_defeq::<OneList, List::Cons<Nat::AsType, One, NilNat>>();
    assert_defeq::<OneListTrailing, List::Cons<Nat::AsType, One, NilNat>>();
    assert_defeq::<List12, List12Spelled>();
    assert_defeq::<List123, List123Spelled>();
    assert_defeq::<
        List::lit![Bool::AsType; Bool::True, Bool::False],
        List::lit![Bool::AsType; Bool::True, Bool::False,],
    >();
}

#[test]
fn list_operations() {
    type NilNat = List::Nil<Nat::AsType>;
    type List1 = List::lit![Nat::AsType; One];
    type List12 = List::lit![Nat::AsType; One, Two];
    type List34 = List::lit![Nat::AsType; Three, Four];
    type List123 = List::lit![Nat::AsType; One, Two, Three];
    type List1234 = List::lit![Nat::AsType; One, Two, Three, Four];
    type List4321 = List::lit![Nat::AsType; Four, Three, Two, One];
    type List21 = List::lit![Nat::AsType; Two, One];
    type List24 = List::lit![Nat::AsType; Two, Four];
    type ListTF = List::lit![Bool::AsType; Bool::True, Bool::False];
    type List01 = List::lit![Nat::AsType; Zero, One];

    type Appended = List::Append::Call<Nat::AsType, List12, List34>;
    assert_defeq::<Appended, List1234>();
    assert_defeq::<List::Append::Call<Nat::AsType, NilNat, List12>, List12>();
    assert_defeq::<List::Append::Call<Nat::AsType, List12, NilNat>, List12>();

    assert_defeq::<List::Length::Call<Nat::AsType, NilNat>, Zero>();
    assert_defeq::<List::Length::Call<Nat::AsType, List1>, One>();
    assert_defeq::<List::Length::Call<Nat::AsType, List1234>, Four>();

    type Doubled = List::Map::Call<Nat::AsType, Nat::AsType, DoubleFn, List12>;
    type DoubledNil = List::Map::Call<Nat::AsType, Nat::AsType, DoubleFn, NilNat>;
    type Zeroes = List::Map::Call<Nat::AsType, Bool::AsType, IsZeroFn, List01>;
    assert_defeq::<Doubled, List24>();
    assert_defeq::<DoubledNil, NilNat>();
    assert_defeq::<Zeroes, ListTF>();

    type List3 = List::lit![Nat::AsType; Three];
    type SnocNil = List::Snoc::Call<Nat::AsType, NilNat, Three>;
    type Snoc12 = List::Snoc::Call<Nat::AsType, List12, Three>;
    assert_defeq::<SnocNil, List3>();
    assert_defeq::<Snoc12, List123>();

    type ReversedNil = List::Reverse::Call<Nat::AsType, NilNat>;
    type Reversed12 = List::Reverse::Call<Nat::AsType, List12>;
    type Reversed123 = List::Reverse::Call<Nat::AsType, List123>;
    type Reversed1234 = List::Reverse::Call<Nat::AsType, List1234>;
    type TwiceReversed = List::Reverse::Call<Nat::AsType, Reversed1234>;
    type List321 = List::lit![Nat::AsType; Three, Two, One];
    assert_defeq::<ReversedNil, NilNat>();
    assert_defeq::<List::Reverse::Call<Nat::AsType, List1>, List1>();
    assert_defeq::<Reversed12, List21>();
    assert_defeq::<Reversed123, List321>();
    assert_defeq::<Reversed1234, List4321>();
    assert_defeq::<TwiceReversed, List1234>();

    /// Appending the empty list on the left is the identity, for any list.
    fn append_nil_left<T: Type, L: List::AsTrait<T>>()
    where
        List::Append::Call<T, List::Nil<T>, L>: AssertEq<L>,
    {
    }
    append_nil_left::<Nat::AsType, List34>();
}

#[test]
fn vec_literals() {
    type NilNat = Vec::VNil<Nat::AsType>;
    type Empty = Vec::lit![Nat::AsType];
    type EmptySemi = Vec::lit![Nat::AsType;];
    type OneVec = Vec::lit![Nat::AsType; One];
    type OneVecTrailing = Vec::lit![Nat::AsType; One,];
    type Vec12 = Vec::lit![Nat::AsType; One, Two];
    type Vec12Trailing = Vec::lit![Nat::AsType; One, Two,];
    type V1 = Vec::VCons<Nat::AsType, Two, NilNat>;
    type V12 = Vec::VCons<Nat::AsType, One, V1>;
    type VOne = Vec::VCons<Nat::AsType, One, NilNat>;
    type Bools = Vec::lit![Bool::AsType; Bool::False, Bool::True];
    type BoolsTrailing = Vec::lit![Bool::AsType; Bool::False, Bool::True,];
    assert_defeq::<Empty, NilNat>();
    assert_defeq::<EmptySemi, NilNat>();
    assert_defeq::<OneVec, VOne>();
    assert_defeq::<OneVecTrailing, VOne>();
    assert_defeq::<Vec12, V12>();
    assert_defeq::<Vec12Trailing, V12>();
    assert_defeq::<Bools, BoolsTrailing>();
}

#[test]
fn vec_append() {
    type NilNat = Vec::VNil<Nat::AsType>;
    type V1 = Vec::lit![Nat::AsType; One];
    type V2 = Vec::lit![Nat::AsType; Two];
    type V3 = Vec::lit![Nat::AsType; Three];
    type V12 = Vec::lit![Nat::AsType; One, Two];
    type V123 = Vec::lit![Nat::AsType; One, Two, Three];
    type V312 = Vec::lit![Nat::AsType; Three, One, Two];
    type V123123 = Vec::lit![Nat::AsType; One, Two, Three, One, Two, Three];

    type Appended = Vec::Append::Call<Nat::AsType, V12, V3>;
    type AppendedRight = Vec::Append::Call<Nat::AsType, V3, V12>;
    type Doubled = Vec::Append::Call<Nat::AsType, V123, V123>;
    type Chained = Vec::Append::Call<Nat::AsType, Vec::Append::Call<Nat::AsType, V1, V2>, V1>;
    type V121 = Vec::lit![Nat::AsType; One, Two, One];
    assert_defeq::<Appended, V123>();
    assert_defeq::<AppendedRight, V312>();
    assert_defeq::<Doubled, V123123>();
    assert_defeq::<Vec::Append::Call<Nat::AsType, NilNat, V12>, V12>();
    assert_defeq::<Vec::Append::Call<Nat::AsType, V12, NilNat>, V12>();
    assert_defeq::<Chained, V121>();

    /// Appending to the empty vector is the identity, for any element type
    /// and vector.
    fn append_nil_left<T: Type, V2: Vec::AsTrait<T>>()
    where
        Vec::Append::Call<T, Vec::VNil<T>, V2>: AssertEq<V2>,
    {
    }
    append_nil_left::<Nat::AsType, V3>();
}

#[test]
fn vec_head_and_tail() {
    type V1 = Vec::lit![Nat::AsType; One];
    type V12 = Vec::lit![Nat::AsType; One, Two];
    type V123 = Vec::lit![Nat::AsType; One, Two, Three];
    type V2 = Vec::lit![Nat::AsType; Two];
    type V23 = Vec::lit![Nat::AsType; Two, Three];
    type V3 = Vec::lit![Nat::AsType; Three];
    type NilNat = Vec::VNil<Nat::AsType>;

    type Head1 = Vec::Head::Call<Nat::AsType, Zero, V1>;
    type Head12 = Vec::Head::Call<Nat::AsType, One, V12>;
    type Head123 = Vec::Head::Call<Nat::AsType, Two, V123>;
    assert_defeq::<Head1, One>();
    assert_defeq::<Head12, One>();
    assert_defeq::<Head123, One>();

    type Tail1 = Vec::Tail::Call<Nat::AsType, Zero, V1>;
    type Tail12 = Vec::Tail::Call<Nat::AsType, One, V12>;
    type Tail123 = Vec::Tail::Call<Nat::AsType, Two, V123>;
    assert_defeq::<Tail1, NilNat>();
    assert_defeq::<Tail12, V2>();
    assert_defeq::<Tail123, V23>();

    /// The head of the tail of a two-element vector is its second element,
    /// and the tail of the tail of a three-element vector has one element.
    type HeadOfTail12 = Vec::Head::Call<Nat::AsType, Zero, Tail12>;
    type TailOfTail123 = Vec::Tail::Call<Nat::AsType, One, Tail123>;
    assert_defeq::<HeadOfTail12, Two>();
    assert_defeq::<TailOfTail123, V3>();

    /// Reversing the empty vector is the empty vector, for any element type.
    fn reverse_nil<T: Type>() where Vec::Reverse::Call<T, Vec::VNil<T>>: AssertEq<Vec::VNil<T>> {}
    reverse_nil::<Nat::AsType>();
}

#[test]
fn vec_zip() {
    type PairNat = Pair::AsType<Nat::AsType, Nat::AsType>;
    type V1 = Vec::lit![Nat::AsType; One];
    type V12 = Vec::lit![Nat::AsType; One, Two];
    type V34 = Vec::lit![Nat::AsType; Three, Four];
    type NilNat = Vec::VNil<Nat::AsType>;

    /// The receiver is the last argument; `V2` precedes it.
    type Zipped = Vec::Zip::Call<Nat::AsType, Nat::AsType, V34, V12>;
    type ZHead = Vec::Head::Call<PairNat, One, Zipped>;
    assert_defeq::<FstOf<ZHead>, One>();
    assert_defeq::<SndOf<ZHead>, Three>();

    type ZTail = Vec::Tail::Call<PairNat, One, Zipped>;
    type ZTailHead = Vec::Head::Call<PairNat, Zero, ZTail>;
    assert_defeq::<FstOf<ZTailHead>, Two>();
    assert_defeq::<SndOf<ZTailHead>, Four>();

    type Firsts = Vec::Map::Call<PairNat, Nat::AsType, FirstFn, Zipped>;
    assert_defeq::<Firsts, V12>();

    type ZippedOnes = Vec::Zip::Call<Nat::AsType, Nat::AsType, V1, V1>;
    type ZippedOnesHead = Vec::Head::Call<PairNat, Zero, ZippedOnes>;
    assert_defeq::<FstOf<ZippedOnesHead>, One>();
    assert_defeq::<SndOf<ZippedOnesHead>, One>();

    type ZippedNils =
        Vec::Zip::Call<Nat::AsType, Nat::AsType, NilNat, Vec::VNil<Nat::AsType>>;
    assert_defeq::<ZippedNils, Vec::VNil<PairNat>>();
}

#[test]
fn vec_map() {
    type V12 = Vec::lit![Nat::AsType; One, Two];
    type V24 = Vec::lit![Nat::AsType; Two, Four];
    type V01 = Vec::lit![Nat::AsType; Zero, One];
    type VT = Vec::lit![Bool::AsType; Bool::True];
    type VF = Vec::lit![Bool::AsType; Bool::False];
    type TF = Vec::lit![Bool::AsType; Bool::True, Bool::False];
    type NilNat = Vec::VNil<Nat::AsType>;

    type Doubled = Vec::Map::Call<Nat::AsType, Nat::AsType, DoubleFn, V12>;
    type Zeroes = Vec::Map::Call<Nat::AsType, Bool::AsType, IsZeroFn, V01>;
    type Negated = Vec::Map::Call<Bool::AsType, Bool::AsType, NegateFn, VT>;
    type Empty = Vec::Map::Call<Nat::AsType, Nat::AsType, SuccFn, NilNat>;
    assert_defeq::<Doubled, V24>();
    assert_defeq::<Zeroes, TF>();
    assert_defeq::<Negated, VF>();
    assert_defeq::<Empty, NilNat>();
}

#[test]
fn vec_snoc_and_reverse() {
    type NilNat = Vec::VNil<Nat::AsType>;
    type V1 = Vec::lit![Nat::AsType; One];
    type V2 = Vec::lit![Nat::AsType; Two];
    type V3 = Vec::lit![Nat::AsType; Three];
    type V12 = Vec::lit![Nat::AsType; One, Two];
    type V123 = Vec::lit![Nat::AsType; One, Two, Three];
    type V21 = Vec::lit![Nat::AsType; Two, One];
    type V321 = Vec::lit![Nat::AsType; Three, Two, One];

    type SnocNil = Vec::Snoc::Call<Nat::AsType, NilNat, Three>;
    type Snoc12 = Vec::Snoc::Call<Nat::AsType, V12, Three>;
    assert_defeq::<SnocNil, V3>();
    assert_defeq::<Snoc12, V123>();

    type ReversedNil = Vec::Reverse::Call<Nat::AsType, NilNat>;
    type Reversed1 = Vec::Reverse::Call<Nat::AsType, V1>;
    type Reversed12 = Vec::Reverse::Call<Nat::AsType, V12>;
    type Reversed123 = Vec::Reverse::Call<Nat::AsType, V123>;
    type Reversed2 = Vec::Reverse::Call<Nat::AsType, V2>;
    type TwiceReversed = Vec::Reverse::Call<Nat::AsType, Reversed123>;
    assert_defeq::<ReversedNil, NilNat>();
    assert_defeq::<Reversed1, V1>();
    assert_defeq::<Reversed2, V2>();
    assert_defeq::<Reversed12, V21>();
    assert_defeq::<Reversed123, V321>();
    assert_defeq::<TwiceReversed, V123>();
}

#[test]
fn vec_index() {
    type V123 = Vec::lit![Nat::AsType; One, Two, Three];
    type V5 = Vec::lit![Nat::AsType; Five];
    type Reversed = Vec::Reverse::Call<Nat::AsType, V123>;
    type I0 = Fin::lit!(0 below 3);
    type I1 = Fin::lit!(1 below 3);
    type I2 = Fin::lit!(2 below 3);
    type I0of1 = Fin::lit!(0 below 1);
    type I1of2 = Fin::lit!(1 below 2);
    type BoolVec = Vec::lit![Bool::AsType; Bool::True, Bool::False];

    type First = Vec::Index::Call<Nat::AsType, V123, I0>;
    type Second = Vec::Index::Call<Nat::AsType, V123, I1>;
    type Third = Vec::Index::Call<Nat::AsType, V123, I2>;
    assert_defeq::<First, One>();
    assert_defeq::<Second, Two>();
    assert_defeq::<Third, Three>();

    type RevFirst = Vec::Index::Call<Nat::AsType, Reversed, I0>;
    type RevSecond = Vec::Index::Call<Nat::AsType, Reversed, I1>;
    type RevThird = Vec::Index::Call<Nat::AsType, Reversed, I2>;
    assert_defeq::<RevFirst, Three>();
    assert_defeq::<RevSecond, Two>();
    assert_defeq::<RevThird, One>();

    type Single = Vec::Index::Call<Nat::AsType, V5, I0of1>;
    assert_defeq::<Single, Five>();

    type BoolSecond = Vec::Index::Call<Bool::AsType, BoolVec, I1of2>;
    assert_defeq::<BoolSecond, Bool::False>();
}

/// The literal macros spell every path with `$crate`, so they also work in a
/// module that imports nothing from `du_t3::std`.
mod without_imports {
    use du_t3::AssertEq;

    /// Definitional equality assertion.
    fn assert_defeq<L: AssertEq<R>, R>() {}

    #[test]
    fn literal_macros_need_no_imports() {
        type Three = du_t3::std::Nat::lit!(3);
        type Four = du_t3::std::Nat::Succ<Three>;
        assert_defeq::<Four, du_t3::std::Nat::lit!(4)>();

        fn check_fin<I: du_t3::std::Fin::AsTrait<N = du_t3::std::Nat::lit!(5)>>() {}
        check_fin::<du_t3::std::Fin::lit!(2 below 5)>();

        type List12 = du_t3::std::List::lit![
            du_t3::std::Nat::AsType;
            du_t3::std::Nat::lit!(1),
            du_t3::std::Nat::lit!(2),
        ];
        type List12Spelled = du_t3::std::List::Cons<
            du_t3::std::Nat::AsType,
            du_t3::std::Nat::lit!(1),
            du_t3::std::List::lit![du_t3::std::Nat::AsType; du_t3::std::Nat::lit!(2)],
        >;
        assert_defeq::<List12, List12Spelled>();

        type Vec7 = du_t3::std::Vec::lit![du_t3::std::Nat::AsType; du_t3::std::Nat::lit!(7)];
        type Vec7Spelled = du_t3::std::Vec::VCons<
            du_t3::std::Nat::AsType,
            du_t3::std::Nat::lit!(7),
            du_t3::std::Vec::lit![du_t3::std::Nat::AsType],
        >;
        assert_defeq::<Vec7, Vec7Spelled>();
    }
}
