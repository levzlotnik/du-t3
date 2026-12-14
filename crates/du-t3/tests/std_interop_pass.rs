//! Cross-crate interop tests for `du_t3::std`: `du_t3::program!` code written
//! in a downstream crate that consumes the upstream domains of the standard
//! library, depending on the `du-t3` facade alone and carrying no crate-level
//! `#![allow(...)]`.
//!
//! A downstream `zfn` matches on upstream constructors (`TNat`, `TList`, the
//! indexed `TVec`, `TOption`, and the record `TPair`), calls the library's
//! associated operations (`TNat::Add`, `TNat::Cmp`, `TBool::Not`, `TBool::Or`,
//! `TBool::If`, `TResult::IsOk`, `TPair::Swap`, `TVec::Index`), and uses the
//! literal macros inside surface syntax, exactly as it would with domains of
//! its own. Upstream constructors are imported by the qualified path
//! `du_t3::std::TVec::intro::*` inside a top-level `zfn` body.

#![cfg(feature = "std")]

du_t3::setup!();

use du_t3::std::{TBool, TFin, TList, TNat, TOption, TOrdering, TPair, TResult, TVec};

du_t3::program! {
    /// The sum of a list of natural numbers.
    zfn Sum<L: TList::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use TList::intro::*;
        match L as TList::AsTrait<TNat::AsType> {
            Nil<TNat::AsType> => TNat::Zero,
            Cons<TNat::AsType, Head: TNat::AsTrait, Tail: TList::AsTrait<TNat::AsType>> =>
                TNat::Add::Call<Head, Sum::Call<Tail>>,
        }
    }

    /// The sum of a vector of natural numbers: the receiver's index is bound
    /// to its own projection, as for any indexed scrutinee.
    zfn Total<V: TVec::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match V as TVec::AsTrait<TNat::AsType, N: TNat::AsTrait = V::N> {
            VNil<TNat::AsType> => TNat::Zero,
            VCons<TNat::AsType, Head: TNat::AsTrait, Tail: TVec::AsTrait<TNat::AsType>> =>
                TNat::Add::Call<Head, Total::Call<Tail>>,
        }
    }

    /// The head of a vector through the library's `Index` at index zero.
    zfn FirstOf<K: TNat::AsTrait, V: TVec::AsTrait<TNat::AsType, N = TNat::Succ<K>>>: TypeCheck<TNat::AsType> {
        TVec::Index::Call<TNat::AsType, V, TFin::FZero<K>>
    }

    /// A literal written inside surface syntax.
    zfn SevenLit<U: Unit::AsTrait>: TNat::AsTrait {
        TNat::lit!(7)
    }

    /// Logical implication `A => B` built from the library's `Not` and `Or`.
    zfn Implies<A: TBool::AsTrait, B: TBool::AsTrait>: TBool::AsTrait {
        TBool::Or::Call<TBool::Not::Call<A>, B>
    }

    /// The library conditional, applied to a caller-supplied branch type.
    zfn Choose<T: Type, B: TBool::AsTrait, X: TypeCheck<T>, Y: TypeCheck<T>>: TypeCheck<T> {
        TBool::If::Call<T, B, X, Y>
    }

    /// The comparison of two naturals with its verdict reversed.
    zfn FlippedCmp<A: TNat::AsTrait, B: TNat::AsTrait>: TOrdering::AsTrait {
        TOrdering::Reverse::Call<TNat::Cmp::Call<A, B>>
    }

    /// `One` when the result holds a success value, `Zero` otherwise. The
    /// library conditional produces a term of its branch type, so the result
    /// carries the checking judgement rather than the point judgement of `TNat`.
    zfn OkFlag<R: TResult::AsTrait<TNat::AsType, TBool::AsType>>: TypeCheck<TNat::AsType> {
        TBool::If::Call<
            TNat::AsType,
            TResult::IsOk::Call<TNat::AsType, TBool::AsType, R>,
            TNat::Succ<TNat::Zero>,
            TNat::Zero,
        >
    }

    /// Folds an optional natural into a successor, matching the upstream
    /// constructors directly.
    zfn SuccSome<O: TOption::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TOption::intro::*;
        match O as TOption::AsTrait<TNat::AsType> {
            None<TNat::AsType> => TNat::Zero,
            Some<TNat::AsType, Val: TNat::AsTrait> => TNat::Succ<Val>,
        }
    }

    /// Swaps a pair of naturals twice, through the library's `Swap`.
    zfn SwapTwice<P: TPair::AsTrait<TNat::AsType, TNat::AsType>>: TPair::AsTrait<TNat::AsType, TNat::AsType> {
        TPair::Swap::Call<TNat::AsType, TNat::AsType, TPair::Swap::Call<TNat::AsType, TNat::AsType, P>>
    }

    /// The first component of a pair, read by matching on the record's data
    /// carrier.
    zfn FirstComponent<P: TPair::AsTrait<TNat::AsType, TNat::AsType>>: TypeCheck<TNat::AsType> {
        match P as TPair::AsTrait<TNat::AsType, TNat::AsType> {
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
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

#[test]
fn downstream_zfns_consume_std_domains() {
    type List123 = TList::lit![TNat::AsType; One, Two, Three];
    type List4 = TList::lit![TNat::AsType; Four];
    type Sum123 = Sum::Call<List123>;
    type Sum4 = Sum::Call<List4>;
    assert_defeq::<Sum123, Six>();
    assert_defeq::<Sum::Call<TList::Nil<TNat::AsType>>, Zero>();
    assert_defeq::<Sum4, Four>();

    type Vec123 = TVec::lit![TNat::AsType; One, Two, Three];
    type Total123 = Total::Call<Vec123>;
    assert_defeq::<Total123, Six>();
    assert_defeq::<Total::Call<TVec::VNil<TNat::AsType>>, Zero>();

    type Head123 = FirstOf::Call<Two, Vec123>;
    assert_defeq::<Head123, One>();

    type SevenTerm = SevenLit::Call<Unit::Tt>;
    assert_defeq::<SevenTerm, TNat::lit!(7)>();
    assert_defeq::<SevenTerm, Seven>();
    assert_defeq::<TNat::Add::Call<SevenTerm, One>, Eight>();
}

#[test]
fn downstream_zfns_call_std_operations() {
    type ImpliesTT = Implies::Call<TBool::True, TBool::True>;
    type ImpliesFT = Implies::Call<TBool::False, TBool::False>;
    type ImpliesTF = Implies::Call<TBool::True, TBool::False>;
    assert_defeq::<ImpliesTT, TBool::True>();
    assert_defeq::<ImpliesFT, TBool::True>();
    assert_defeq::<ImpliesTF, TBool::False>();

    type ChosenOne = Choose::Call<TNat::AsType, TBool::True, One, Two>;
    type ChosenTwo = Choose::Call<TNat::AsType, TBool::False, One, Two>;
    assert_defeq::<ChosenOne, One>();
    assert_defeq::<ChosenTwo, Two>();

    type FlippedLT = FlippedCmp::Call<One, Two>;
    type FlippedGT = FlippedCmp::Call<Two, One>;
    assert_defeq::<FlippedLT, TOrdering::Greater>();
    assert_defeq::<FlippedGT, TOrdering::Less>();

    type OkFlagOk = OkFlag::Call<TResult::Ok<TNat::AsType, TBool::AsType, One>>;
    type OkFlagErr = OkFlag::Call<TResult::Err<TNat::AsType, TBool::AsType, TBool::True>>;
    assert_defeq::<OkFlagOk, One>();
    assert_defeq::<OkFlagErr, Zero>();

    type SuccSomeTwo = SuccSome::Call<TOption::Some<TNat::AsType, Two>>;
    type SuccNone = SuccSome::Call<TOption::None<TNat::AsType>>;
    assert_defeq::<SuccSomeTwo, Three>();
    assert_defeq::<SuccNone, Zero>();
}

#[test]
fn downstream_zfns_use_std_records() {
    type Swapped = SwapTwice::Call<Pair12>;
    type SwappedFst = FirstComponent::Call<Swapped>;
    type PairFst = TPair::Fst<TNat::AsType, TNat::AsType, Swapped>;
    type PairSnd = TPair::Snd<TNat::AsType, TNat::AsType, Swapped>;
    assert_defeq::<SwappedFst, One>();
    assert_defeq::<PairFst, One>();
    assert_defeq::<PairSnd, Two>();

    type DirectFst = FirstComponent::Call<Pair12>;
    assert_defeq::<DirectFst, One>();
}
