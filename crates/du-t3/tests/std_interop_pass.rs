//! Cross-crate interop tests for `du_t3::std`: `du_t3::program!` code written
//! in a downstream crate that consumes the upstream domains of the standard
//! library, depending on the `du-t3` facade alone and carrying no crate-level
//! `#![allow(...)]`.

#![cfg(feature = "std")]

du_t3::setup!();

use du_t3::std::{TBool, TFin, TList, TNat, TOption, TOrdering, TPair, TResult, TVec};

du_t3::program! {
    use TBool::{If, Not, Or} is zfn;
    use TNat::{Add, Cmp} is zfn;
    use TOrdering::Reverse is zfn;
    use TPair::Swap is zfn;
    use TResult::IsOk is zfn;
    use TVec::Index is zfn;

    /// The sum of a list of natural numbers.
    zfn Sum<L: TList::Value<TNat::AsType>>: TNat::Value {
        use TList::intro::*;
        match L as TList::Value<TNat::AsType> {
            Nil<TNat::AsType> => TNat::Zero,
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                TNat::Add<Head, Sum<Tail>>,
        }
    }

    /// The sum of a vector of natural numbers: the receiver's index is bound
    /// to its own projection, as for any indexed scrutinee.
    zfn Total<V: TVec::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                TNat::Add<Head, Total<Tail>>,
        }
    }

    /// The head of a vector through the library's `Index` at index zero.
    zfn FirstOf<K: TNat::Value, V: TVec::Value<TNat::AsType, N = TNat::Succ<K>>>: OfType<TNat::AsType> {
        TVec::Index<TNat::AsType, V, TFin::FZero<K>>
    }

    /// A literal written inside surface syntax.
    zfn SevenLit<U: Unit::Value>: TNat::Value {
        TNat::lit!(7)
    }

    /// Logical implication `A => B` built from the library's `Not` and `Or`.
    zfn Implies<A: TBool::Value, B: TBool::Value>: TBool::Value {
        TBool::Or<TBool::Not<A>, B>
    }

    /// The library conditional, applied to a caller-supplied branch type.
    zfn Choose<T: Type, B: TBool::Value, X: OfType<T>, Y: OfType<T>>: OfType<T> {
        TBool::If<T, B, X, Y>
    }

    /// The comparison of two naturals with its verdict reversed.
    zfn FlippedCmp<A: TNat::Value, B: TNat::Value>: TOrdering::Value {
        TOrdering::Reverse<TNat::Cmp<A, B>>
    }

    /// `One` when the result holds a success value, `Zero` otherwise.
    zfn OkFlag<R: TResult::Value<TNat::AsType, TBool::AsType>>: OfType<TNat::AsType> {
        TBool::If<
            TNat::AsType,
            TResult::IsOk<TNat::AsType, TBool::AsType, R>,
            TNat::Succ<TNat::Zero>,
            TNat::Zero,
        >
    }

    /// Folds an optional natural into a successor, matching the upstream
    /// constructors directly.
    zfn SuccSome<O: TOption::Value<TNat::AsType>>: TNat::Value {
        use du_t3::std::TOption::intro::*;
        match O as TOption::Value<TNat::AsType> {
            None<TNat::AsType> => TNat::Zero,
            Some<TNat::AsType, Val: TNat::Value> => TNat::Succ<Val>,
        }
    }

    /// Swaps a pair of naturals twice, through the library's `Swap`.
    zfn SwapTwice<P: TPair::Value<TNat::AsType, TNat::AsType>>: TPair::Value<TNat::AsType, TNat::AsType> {
        TPair::Swap<TNat::AsType, TNat::AsType, TPair::Swap<TNat::AsType, TNat::AsType, P>>
    }

    /// The first component of a pair, read by matching on the record's data
    /// carrier.
    zfn FirstComponent<P: TPair::Value<TNat::AsType, TNat::AsType>>: OfType<TNat::AsType> {
        match P as TPair::Value<TNat::AsType, TNat::AsType> {
            TPair::Data<TNat::AsType, TNat::AsType, I: TPair::Interface<TNat::AsType, TNat::AsType>> =>
                <I as TPair::Interface<TNat::AsType, TNat::AsType>>::Fst,
        }
    }
}

type Zero = TNat::Zero;
type One = TNat::Succ<Zero>;
type Two = TNat::Succ<One>;
type Three = TNat::Succ<Two>;
type Four = TNat::Succ<Three>;
type Six = TNat::Succ<TNat::Succ<TNat::Succ<Three>>>;
type Seven = TNat::Succ<Six>;
type Eight = TNat::Succ<Seven>;

/// A `TPair<TNat, TNat>` witness holding `One` and `Two`.
struct Pair12Witness;
impl TPair::Interface<TNat::AsType, TNat::AsType> for Pair12Witness {
    type Fst = One;
    type Snd = Two;
}
type Pair12 = TPair::Data<TNat::AsType, TNat::AsType, Pair12Witness>;

/// Definitional equality assertion.
fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

#[test]
fn downstream_zfns_consume_std_domains() {
    type List123 = TList::lit![TNat::AsType; One, Two, Three];
    type List4 = TList::lit![TNat::AsType; Four];
    type Sum123 = Sum<List123>;
    type Sum4 = Sum<List4>;
    assert_defeq::<Sum123, Six>();
    assert_defeq::<Sum<TList::Nil<TNat::AsType>>, Zero>();
    assert_defeq::<Sum4, Four>();

    type Vec123 = TVec::lit![TNat::AsType; One, Two, Three];
    type Total123 = Total<Vec123>;
    assert_defeq::<Total123, Six>();
    assert_defeq::<Total<TVec::VNil<TNat::AsType>>, Zero>();

    type Head123 = FirstOf<Two, Vec123>;
    assert_defeq::<Head123, One>();

    type SevenTerm = SevenLit<Unit::Tt>;
    assert_defeq::<SevenTerm, TNat::lit!(7)>();
    assert_defeq::<SevenTerm, Seven>();
    assert_defeq::<TNat::Add<SevenTerm, One>, Eight>();
}

#[test]
fn downstream_zfns_call_std_operations() {
    type ImpliesTT = Implies<TBool::True, TBool::True>;
    type ImpliesFT = Implies<TBool::False, TBool::False>;
    type ImpliesTF = Implies<TBool::True, TBool::False>;
    assert_defeq::<ImpliesTT, TBool::True>();
    assert_defeq::<ImpliesFT, TBool::True>();
    assert_defeq::<ImpliesTF, TBool::False>();

    type ChosenOne = Choose<TNat::AsType, TBool::True, One, Two>;
    type ChosenTwo = Choose<TNat::AsType, TBool::False, One, Two>;
    assert_defeq::<ChosenOne, One>();
    assert_defeq::<ChosenTwo, Two>();

    type FlippedLT = FlippedCmp<One, Two>;
    type FlippedGT = FlippedCmp<Two, One>;
    assert_defeq::<FlippedLT, TOrdering::Greater>();
    assert_defeq::<FlippedGT, TOrdering::Less>();

    type OkFlagOk = OkFlag<TResult::Ok<TNat::AsType, TBool::AsType, One>>;
    type OkFlagErr = OkFlag<TResult::Err<TNat::AsType, TBool::AsType, TBool::True>>;
    assert_defeq::<OkFlagOk, One>();
    assert_defeq::<OkFlagErr, Zero>();

    type SuccSomeTwo = SuccSome<TOption::Some<TNat::AsType, Two>>;
    type SuccNone = SuccSome<TOption::None<TNat::AsType>>;
    assert_defeq::<SuccSomeTwo, Three>();
    assert_defeq::<SuccNone, Zero>();
}

#[test]
fn downstream_zfns_use_std_records() {
    type Swapped = SwapTwice<Pair12>;
    type SwappedFst = FirstComponent<Swapped>;
    type PairFst = TPair::Fst<TNat::AsType, TNat::AsType, Swapped>;
    type PairSnd = TPair::Snd<TNat::AsType, TNat::AsType, Swapped>;
    assert_defeq::<SwappedFst, One>();
    assert_defeq::<PairFst, One>();
    assert_defeq::<PairSnd, Two>();

    type DirectFst = FirstComponent<Pair12>;
    assert_defeq::<DirectFst, One>();
}
