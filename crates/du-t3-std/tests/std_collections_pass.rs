//! Passing integration tests for the collections of `du_t3::std` (`TList` and
//! `TVec`), compiled as a downstream crate that depends on the `du-t3` facade
//! alone and carries no crate-level `#![allow(...)]`.
//!
//! Every operation is checked with `AssertEq` through `du_t3::std::...`:
//! `TList` (`lit!`, `Append`, `Length`, `Map`, `Snoc`, `Reverse`) and `TVec`
//! (`lit!`, `Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`,
//! `Index`, including indexing elements 0, 1, and 2 of a three-element vector).
//! The `Map` operations take their function at the shared `TFn` signature; the
//! terms implementing it are written in plain Rust, since a `zfn as TFn`
//! implementation would have to be generic in both types. Literal results are
//! bound by type aliases first: rustc's parser rejects a type-level macro
//! invocation followed directly by `>` inside another type's generic
//! arguments, so `TVec<TVec::lit![T; a]>` does not parse while
//! `type V = TVec::lit![T; a]; TVec<V>` does.

du_t3::setup!();

use du_t3::std::{TBool, TFin, TFn, TList, TNat, TPair, TVec};

type Zero = TNat::Zero;
type One = TNat::Succ<Zero>;
type Two = TNat::Succ<One>;
type Three = TNat::Succ<Two>;
type Four = TNat::Succ<Three>;
type Five = TNat::Succ<Four>;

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

/// A `TFn<TPair<TNat, TNat>, TNat>` term taking the first component.
struct First;
impl TFn::Interface<TPair::AsType<TNat::AsType, TNat::AsType>, TNat::AsType> for First {}
impl<X: TPair::AsTrait<TNat::AsType, TNat::AsType>>
    TFn::Eval<TPair::AsType<TNat::AsType, TNat::AsType>, TNat::AsType, X> for First
{
    type Out = X::Fst;
}
type FirstFn = TFn::Lambda<TPair::AsType<TNat::AsType, TNat::AsType>, TNat::AsType, First>;

/// Definitional equality assertion.
fn assert_defeq<L: AssertEq<R>, R>() {}

#[test]
fn list_literals() {
    type NilNat = TList::Nil<TNat::AsType>;
    type Empty = TList::lit![TNat::AsType];
    type EmptySemi = TList::lit![TNat::AsType;];
    type OneList = TList::lit![TNat::AsType; One];
    type OneListTrailing = TList::lit![TNat::AsType; One,];
    type List12 = TList::lit![TNat::AsType; One, Two];
    type List123 = TList::lit![TNat::AsType; One, Two, Three,];
    type List12Spelled = TList::Cons<TNat::AsType, One, TList::Cons<TNat::AsType, Two, NilNat>>;
    type List123Spelled = TList::Cons<
        TNat::AsType,
        One,
        TList::Cons<TNat::AsType, Two, TList::Cons<TNat::AsType, Three, NilNat>>,
    >;
    assert_defeq::<Empty, NilNat>();
    assert_defeq::<EmptySemi, NilNat>();
    assert_defeq::<OneList, TList::Cons<TNat::AsType, One, NilNat>>();
    assert_defeq::<OneListTrailing, TList::Cons<TNat::AsType, One, NilNat>>();
    assert_defeq::<List12, List12Spelled>();
    assert_defeq::<List123, List123Spelled>();
    assert_defeq::<
        TList::lit![TBool::AsType; TBool::True, TBool::False],
        TList::lit![TBool::AsType; TBool::True, TBool::False,],
    >();
}

#[test]
fn list_operations() {
    type NilNat = TList::Nil<TNat::AsType>;
    type List1 = TList::lit![TNat::AsType; One];
    type List12 = TList::lit![TNat::AsType; One, Two];
    type List34 = TList::lit![TNat::AsType; Three, Four];
    type List123 = TList::lit![TNat::AsType; One, Two, Three];
    type List1234 = TList::lit![TNat::AsType; One, Two, Three, Four];
    type List4321 = TList::lit![TNat::AsType; Four, Three, Two, One];
    type List21 = TList::lit![TNat::AsType; Two, One];
    type List24 = TList::lit![TNat::AsType; Two, Four];
    type ListTF = TList::lit![TBool::AsType; TBool::True, TBool::False];
    type List01 = TList::lit![TNat::AsType; Zero, One];

    type Appended = TList::Append::Call<TNat::AsType, List12, List34>;
    assert_defeq::<Appended, List1234>();
    assert_defeq::<TList::Append::Call<TNat::AsType, NilNat, List12>, List12>();
    assert_defeq::<TList::Append::Call<TNat::AsType, List12, NilNat>, List12>();

    assert_defeq::<TList::Length::Call<TNat::AsType, NilNat>, Zero>();
    assert_defeq::<TList::Length::Call<TNat::AsType, List1>, One>();
    assert_defeq::<TList::Length::Call<TNat::AsType, List1234>, Four>();

    type Doubled = TList::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, List12>;
    type DoubledNil = TList::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, NilNat>;
    type Zeroes = TList::Map::Call<TNat::AsType, TBool::AsType, IsZeroFn, List01>;
    assert_defeq::<Doubled, List24>();
    assert_defeq::<DoubledNil, NilNat>();
    assert_defeq::<Zeroes, ListTF>();

    type List3 = TList::lit![TNat::AsType; Three];
    type SnocNil = TList::Snoc::Call<TNat::AsType, NilNat, Three>;
    type Snoc12 = TList::Snoc::Call<TNat::AsType, List12, Three>;
    assert_defeq::<SnocNil, List3>();
    assert_defeq::<Snoc12, List123>();

    type ReversedNil = TList::Reverse::Call<TNat::AsType, NilNat>;
    type Reversed12 = TList::Reverse::Call<TNat::AsType, List12>;
    type Reversed123 = TList::Reverse::Call<TNat::AsType, List123>;
    type Reversed1234 = TList::Reverse::Call<TNat::AsType, List1234>;
    type TwiceReversed = TList::Reverse::Call<TNat::AsType, Reversed1234>;
    type List321 = TList::lit![TNat::AsType; Three, Two, One];
    assert_defeq::<ReversedNil, NilNat>();
    assert_defeq::<TList::Reverse::Call<TNat::AsType, List1>, List1>();
    assert_defeq::<Reversed12, List21>();
    assert_defeq::<Reversed123, List321>();
    assert_defeq::<Reversed1234, List4321>();
    assert_defeq::<TwiceReversed, List1234>();

    /// Appending the empty list on the left is the identity, for any list.
    fn append_nil_left<T: Type, L: TList::AsTrait<T>>()
    where
        TList::Append::Call<T, TList::Nil<T>, L>: AssertEq<L>,
    {
    }
    append_nil_left::<TNat::AsType, List34>();
}

#[test]
fn vec_literals() {
    type NilNat = TVec::VNil<TNat::AsType>;
    type Empty = TVec::lit![TNat::AsType];
    type EmptySemi = TVec::lit![TNat::AsType;];
    type OneVec = TVec::lit![TNat::AsType; One];
    type OneVecTrailing = TVec::lit![TNat::AsType; One,];
    type Vec12 = TVec::lit![TNat::AsType; One, Two];
    type Vec12Trailing = TVec::lit![TNat::AsType; One, Two,];
    type V1 = TVec::VCons<TNat::AsType, Two, NilNat>;
    type V12 = TVec::VCons<TNat::AsType, One, V1>;
    type VOne = TVec::VCons<TNat::AsType, One, NilNat>;
    type Bools = TVec::lit![TBool::AsType; TBool::False, TBool::True];
    type BoolsTrailing = TVec::lit![TBool::AsType; TBool::False, TBool::True,];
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
    type NilNat = TVec::VNil<TNat::AsType>;
    type V1 = TVec::lit![TNat::AsType; One];
    type V2 = TVec::lit![TNat::AsType; Two];
    type V3 = TVec::lit![TNat::AsType; Three];
    type V12 = TVec::lit![TNat::AsType; One, Two];
    type V123 = TVec::lit![TNat::AsType; One, Two, Three];
    type V312 = TVec::lit![TNat::AsType; Three, One, Two];
    type V123123 = TVec::lit![TNat::AsType; One, Two, Three, One, Two, Three];

    type Appended = TVec::Append::Call<TNat::AsType, V12, V3>;
    type AppendedRight = TVec::Append::Call<TNat::AsType, V3, V12>;
    type Doubled = TVec::Append::Call<TNat::AsType, V123, V123>;
    type Chained = TVec::Append::Call<TNat::AsType, TVec::Append::Call<TNat::AsType, V1, V2>, V1>;
    type V121 = TVec::lit![TNat::AsType; One, Two, One];
    assert_defeq::<Appended, V123>();
    assert_defeq::<AppendedRight, V312>();
    assert_defeq::<Doubled, V123123>();
    assert_defeq::<TVec::Append::Call<TNat::AsType, NilNat, V12>, V12>();
    assert_defeq::<TVec::Append::Call<TNat::AsType, V12, NilNat>, V12>();
    assert_defeq::<Chained, V121>();

    /// Appending to the empty vector is the identity, for any element type
    /// and vector.
    fn append_nil_left<T: Type, V2: TVec::AsTrait<T>>()
    where
        TVec::Append::Call<T, TVec::VNil<T>, V2>: AssertEq<V2>,
    {
    }
    append_nil_left::<TNat::AsType, V3>();
}

#[test]
fn vec_head_and_tail() {
    type V1 = TVec::lit![TNat::AsType; One];
    type V12 = TVec::lit![TNat::AsType; One, Two];
    type V123 = TVec::lit![TNat::AsType; One, Two, Three];
    type V2 = TVec::lit![TNat::AsType; Two];
    type V23 = TVec::lit![TNat::AsType; Two, Three];
    type V3 = TVec::lit![TNat::AsType; Three];
    type NilNat = TVec::VNil<TNat::AsType>;

    type Head1 = TVec::Head::Call<TNat::AsType, Zero, V1>;
    type Head12 = TVec::Head::Call<TNat::AsType, One, V12>;
    type Head123 = TVec::Head::Call<TNat::AsType, Two, V123>;
    assert_defeq::<Head1, One>();
    assert_defeq::<Head12, One>();
    assert_defeq::<Head123, One>();

    type Tail1 = TVec::Tail::Call<TNat::AsType, Zero, V1>;
    type Tail12 = TVec::Tail::Call<TNat::AsType, One, V12>;
    type Tail123 = TVec::Tail::Call<TNat::AsType, Two, V123>;
    assert_defeq::<Tail1, NilNat>();
    assert_defeq::<Tail12, V2>();
    assert_defeq::<Tail123, V23>();

    /// The head of the tail of a two-element vector is its second element,
    /// and the tail of the tail of a three-element vector has one element.
    type HeadOfTail12 = TVec::Head::Call<TNat::AsType, Zero, Tail12>;
    type TailOfTail123 = TVec::Tail::Call<TNat::AsType, One, Tail123>;
    assert_defeq::<HeadOfTail12, Two>();
    assert_defeq::<TailOfTail123, V3>();

    /// Reversing the empty vector is the empty vector, for any element type.
    fn reverse_nil<T: Type>() where TVec::Reverse::Call<T, TVec::VNil<T>>: AssertEq<TVec::VNil<T>> {}
    reverse_nil::<TNat::AsType>();
}

#[test]
fn vec_zip() {
    type PairNat = TPair::AsType<TNat::AsType, TNat::AsType>;
    type V1 = TVec::lit![TNat::AsType; One];
    type V12 = TVec::lit![TNat::AsType; One, Two];
    type V34 = TVec::lit![TNat::AsType; Three, Four];
    type NilNat = TVec::VNil<TNat::AsType>;

    /// The receiver is the last argument; `V2` precedes it.
    type Zipped = TVec::Zip::Call<TNat::AsType, TNat::AsType, V34, V12>;
    type ZHead = TVec::Head::Call<PairNat, One, Zipped>;
    assert_defeq::<FstOf<ZHead>, One>();
    assert_defeq::<SndOf<ZHead>, Three>();

    type ZTail = TVec::Tail::Call<PairNat, One, Zipped>;
    type ZTailHead = TVec::Head::Call<PairNat, Zero, ZTail>;
    assert_defeq::<FstOf<ZTailHead>, Two>();
    assert_defeq::<SndOf<ZTailHead>, Four>();

    type Firsts = TVec::Map::Call<PairNat, TNat::AsType, FirstFn, Zipped>;
    assert_defeq::<Firsts, V12>();

    type ZippedOnes = TVec::Zip::Call<TNat::AsType, TNat::AsType, V1, V1>;
    type ZippedOnesHead = TVec::Head::Call<PairNat, Zero, ZippedOnes>;
    assert_defeq::<FstOf<ZippedOnesHead>, One>();
    assert_defeq::<SndOf<ZippedOnesHead>, One>();

    type ZippedNils =
        TVec::Zip::Call<TNat::AsType, TNat::AsType, NilNat, TVec::VNil<TNat::AsType>>;
    assert_defeq::<ZippedNils, TVec::VNil<PairNat>>();
}

#[test]
fn vec_map() {
    type V12 = TVec::lit![TNat::AsType; One, Two];
    type V24 = TVec::lit![TNat::AsType; Two, Four];
    type V01 = TVec::lit![TNat::AsType; Zero, One];
    type VT = TVec::lit![TBool::AsType; TBool::True];
    type VF = TVec::lit![TBool::AsType; TBool::False];
    type TF = TVec::lit![TBool::AsType; TBool::True, TBool::False];
    type NilNat = TVec::VNil<TNat::AsType>;

    type Doubled = TVec::Map::Call<TNat::AsType, TNat::AsType, DoubleFn, V12>;
    type Zeroes = TVec::Map::Call<TNat::AsType, TBool::AsType, IsZeroFn, V01>;
    type Negated = TVec::Map::Call<TBool::AsType, TBool::AsType, NegateFn, VT>;
    type Empty = TVec::Map::Call<TNat::AsType, TNat::AsType, SuccFn, NilNat>;
    assert_defeq::<Doubled, V24>();
    assert_defeq::<Zeroes, TF>();
    assert_defeq::<Negated, VF>();
    assert_defeq::<Empty, NilNat>();
}

#[test]
fn vec_snoc_and_reverse() {
    type NilNat = TVec::VNil<TNat::AsType>;
    type V1 = TVec::lit![TNat::AsType; One];
    type V2 = TVec::lit![TNat::AsType; Two];
    type V3 = TVec::lit![TNat::AsType; Three];
    type V12 = TVec::lit![TNat::AsType; One, Two];
    type V123 = TVec::lit![TNat::AsType; One, Two, Three];
    type V21 = TVec::lit![TNat::AsType; Two, One];
    type V321 = TVec::lit![TNat::AsType; Three, Two, One];

    type SnocNil = TVec::Snoc::Call<TNat::AsType, NilNat, Three>;
    type Snoc12 = TVec::Snoc::Call<TNat::AsType, V12, Three>;
    assert_defeq::<SnocNil, V3>();
    assert_defeq::<Snoc12, V123>();

    type ReversedNil = TVec::Reverse::Call<TNat::AsType, NilNat>;
    type Reversed1 = TVec::Reverse::Call<TNat::AsType, V1>;
    type Reversed12 = TVec::Reverse::Call<TNat::AsType, V12>;
    type Reversed123 = TVec::Reverse::Call<TNat::AsType, V123>;
    type Reversed2 = TVec::Reverse::Call<TNat::AsType, V2>;
    type TwiceReversed = TVec::Reverse::Call<TNat::AsType, Reversed123>;
    assert_defeq::<ReversedNil, NilNat>();
    assert_defeq::<Reversed1, V1>();
    assert_defeq::<Reversed2, V2>();
    assert_defeq::<Reversed12, V21>();
    assert_defeq::<Reversed123, V321>();
    assert_defeq::<TwiceReversed, V123>();
}

#[test]
fn vec_index() {
    type V123 = TVec::lit![TNat::AsType; One, Two, Three];
    type V5 = TVec::lit![TNat::AsType; Five];
    type Reversed = TVec::Reverse::Call<TNat::AsType, V123>;
    type I0 = TFin::lit!(0 below 3);
    type I1 = TFin::lit!(1 below 3);
    type I2 = TFin::lit!(2 below 3);
    type I0of1 = TFin::lit!(0 below 1);
    type I1of2 = TFin::lit!(1 below 2);
    type BoolVec = TVec::lit![TBool::AsType; TBool::True, TBool::False];

    type First = TVec::Index::Call<TNat::AsType, V123, I0>;
    type Second = TVec::Index::Call<TNat::AsType, V123, I1>;
    type Third = TVec::Index::Call<TNat::AsType, V123, I2>;
    assert_defeq::<First, One>();
    assert_defeq::<Second, Two>();
    assert_defeq::<Third, Three>();

    type RevFirst = TVec::Index::Call<TNat::AsType, Reversed, I0>;
    type RevSecond = TVec::Index::Call<TNat::AsType, Reversed, I1>;
    type RevThird = TVec::Index::Call<TNat::AsType, Reversed, I2>;
    assert_defeq::<RevFirst, Three>();
    assert_defeq::<RevSecond, Two>();
    assert_defeq::<RevThird, One>();

    type Single = TVec::Index::Call<TNat::AsType, V5, I0of1>;
    assert_defeq::<Single, Five>();

    type BoolSecond = TVec::Index::Call<TBool::AsType, BoolVec, I1of2>;
    assert_defeq::<BoolSecond, TBool::False>();
}

/// The literal macros spell every path with `$crate`, so they also work in a
/// module that imports nothing from `du_t3::std`.
mod without_imports {
    use du_t3::AssertEq;

    /// Definitional equality assertion.
    fn assert_defeq<L: AssertEq<R>, R>() {}

    #[test]
    fn literal_macros_need_no_imports() {
        type Three = du_t3::std::TNat::lit!(3);
        type Four = du_t3::std::TNat::Succ<Three>;
        assert_defeq::<Four, du_t3::std::TNat::lit!(4)>();

        fn check_fin<I: du_t3::std::TFin::AsTrait<N = du_t3::std::TNat::lit!(5)>>() {}
        check_fin::<du_t3::std::TFin::lit!(2 below 5)>();

        type List12 = du_t3::std::TList::lit![
            du_t3::std::TNat::AsType;
            du_t3::std::TNat::lit!(1),
            du_t3::std::TNat::lit!(2),
        ];
        type List12Spelled = du_t3::std::TList::Cons<
            du_t3::std::TNat::AsType,
            du_t3::std::TNat::lit!(1),
            du_t3::std::TList::lit![du_t3::std::TNat::AsType; du_t3::std::TNat::lit!(2)],
        >;
        assert_defeq::<List12, List12Spelled>();

        type Vec7 = du_t3::std::TVec::lit![du_t3::std::TNat::AsType; du_t3::std::TNat::lit!(7)];
        type Vec7Spelled = du_t3::std::TVec::VCons<
            du_t3::std::TNat::AsType,
            du_t3::std::TNat::lit!(7),
            du_t3::std::TVec::lit![du_t3::std::TNat::AsType],
        >;
        assert_defeq::<Vec7, Vec7Spelled>();
    }
}

/// The uniform `T*` prefix keeps a glob import of `du_t3::std` from shadowing
/// Rust's prelude `Vec`, `Option`, `Result`, or `Ordering`.
mod prelude_coexistence {
    use du_t3::std::*;

    #[test]
    fn glob_import_does_not_shadow_prelude() {
        let vector: Vec<u8> = vec![1, 2, 3];
        assert_eq!(vector.len(), 3);
        let option: Option<u8> = Some(1);
        assert_eq!(option, Some(1));
        let result: Result<u8, ()> = Ok(1);
        assert_eq!(result, Ok(1));
        let ordering = std::cmp::Ordering::Less;
        assert!(ordering.is_lt());
        let _ = core::mem::size_of::<TNat::Zero>();
        let _ = core::mem::size_of::<TBool::True>();
    }
}
