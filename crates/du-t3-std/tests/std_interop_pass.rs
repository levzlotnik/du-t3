//! Cross-crate interop tests for `du_t3::std`: `du_t3::program!` code written
//! in a downstream crate that consumes the upstream domains of the standard
//! library, depending on the `du-t3` facade alone and carrying no crate-level
//! `#![allow(...)]`.
//!
//! A downstream `zfn` matches on upstream constructors (`Nat`, `List`, the
//! indexed `Vec`, `Option`, and the record `Pair`), calls the library's
//! associated operations (`Nat::Add`, `Nat::Cmp`, `Bool::Not`, `Bool::Or`,
//! `Bool::If`, `Result::IsOk`, `Pair::Swap`, `Vec::Index`), and uses the
//! literal macros inside surface syntax, exactly as it would with domains of
//! its own. Since `Vec` and `Option` shadow the prelude names, their
//! constructors are imported by the qualified path `du_t3::std::Vec::intro::*`
//! inside a top-level `zfn` body.

du_t3::setup!();

use du_t3::std::{Bool, Fin, List, Nat, Option, Ordering, Pair, Result, Vec};

du_t3::program! {
    /// The sum of a list of natural numbers.
    zfn Sum<L: List::AsTrait<Nat::AsType>>: Nat::AsTrait {
        use List::intro::*;
        match L as List::AsTrait<Nat::AsType> {
            Nil<Nat::AsType> => Nat::Zero,
            Cons<Nat::AsType, Head: Nat::AsTrait, Tail: List::AsTrait<Nat::AsType>> =>
                Nat::Add::Call<Head, Sum::Call<Tail>>,
        }
    }

    /// The sum of a vector of natural numbers: the receiver's index is bound
    /// to its own projection, as for any indexed scrutinee.
    zfn Total<V: Vec::AsTrait<Nat::AsType>>: Nat::AsTrait {
        use du_t3::std::Vec::intro::*;
        match V as Vec::AsTrait<Nat::AsType, N: Nat::AsTrait = V::N> {
            VNil<Nat::AsType> => Nat::Zero,
            VCons<Nat::AsType, Head: Nat::AsTrait, Tail: Vec::AsTrait<Nat::AsType>> =>
                Nat::Add::Call<Head, Total::Call<Tail>>,
        }
    }

    /// The head of a vector through the library's `Index` at index zero.
    zfn FirstOf<K: Nat::AsTrait, V: Vec::AsTrait<Nat::AsType, N = Nat::Succ<K>>>: TypeCheck<Nat::AsType> {
        Vec::Index::Call<Nat::AsType, V, Fin::FZero<K>>
    }

    /// A literal written inside surface syntax.
    zfn SevenLit<U: Unit::AsTrait>: Nat::AsTrait {
        Nat::lit!(7)
    }

    /// Logical implication `A => B` built from the library's `Not` and `Or`.
    zfn Implies<A: Bool::AsTrait, B: Bool::AsTrait>: Bool::AsTrait {
        Bool::Or::Call<Bool::Not::Call<A>, B>
    }

    /// The library conditional, applied to a caller-supplied branch type.
    zfn Choose<T: Type, B: Bool::AsTrait, X: TypeCheck<T>, Y: TypeCheck<T>>: TypeCheck<T> {
        Bool::If::Call<T, B, X, Y>
    }

    /// The comparison of two naturals with its verdict reversed.
    zfn FlippedCmp<A: Nat::AsTrait, B: Nat::AsTrait>: Ordering::AsTrait {
        Ordering::Reverse::Call<Nat::Cmp::Call<A, B>>
    }

    /// `One` when the result holds a success value, `Zero` otherwise. The
    /// library conditional produces a term of its branch type, so the result
    /// carries the checking judgement rather than the point judgement of `Nat`.
    zfn OkFlag<R: Result::AsTrait<Nat::AsType, Bool::AsType>>: TypeCheck<Nat::AsType> {
        Bool::If::Call<
            Nat::AsType,
            Result::IsOk::Call<Nat::AsType, Bool::AsType, R>,
            Nat::Succ<Nat::Zero>,
            Nat::Zero,
        >
    }

    /// Folds an optional natural into a successor, matching the upstream
    /// constructors directly.
    zfn SuccSome<O: Option::AsTrait<Nat::AsType>>: Nat::AsTrait {
        use du_t3::std::Option::intro::*;
        match O as Option::AsTrait<Nat::AsType> {
            None<Nat::AsType> => Nat::Zero,
            Some<Nat::AsType, Val: Nat::AsTrait> => Nat::Succ<Val>,
        }
    }

    /// Swaps a pair of naturals twice, through the library's `Swap`.
    zfn SwapTwice<P: Pair::AsTrait<Nat::AsType, Nat::AsType>>: Pair::AsTrait<Nat::AsType, Nat::AsType> {
        Pair::Swap::Call<Nat::AsType, Nat::AsType, Pair::Swap::Call<Nat::AsType, Nat::AsType, P>>
    }

    /// The first component of a pair, read by matching on the record's data
    /// carrier.
    zfn FirstComponent<P: Pair::AsTrait<Nat::AsType, Nat::AsType>>: TypeCheck<Nat::AsType> {
        match P as Pair::AsTrait<Nat::AsType, Nat::AsType> {
            Pair::Data<Nat::AsType, Nat::AsType, I: Pair::Interface<Nat::AsType, Nat::AsType>> =>
                <I as Pair::Interface<Nat::AsType, Nat::AsType>>::Fst,
        }
    }
}

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type Three = Nat::Succ<Two>;
type Four = Nat::Succ<Three>;
type Six = Nat::Succ<Nat::Succ<Nat::Succ<Three>>>;
type Seven = Nat::Succ<Six>;
type Eight = Nat::Succ<Seven>;

/// A `Pair<Nat, Nat>` witness holding `One` and `Two`.
struct Pair12Witness;
impl Pair::Interface<Nat::AsType, Nat::AsType> for Pair12Witness {
    type Fst = One;
    type Snd = Two;
}
type Pair12 = Pair::Data<Nat::AsType, Nat::AsType, Pair12Witness>;

/// Definitional equality assertion.
fn assert_defeq<L: AssertEq<R>, R>() {}

#[test]
fn downstream_zfns_consume_std_domains() {
    type List123 = List::lit![Nat::AsType; One, Two, Three];
    type List4 = List::lit![Nat::AsType; Four];
    type Sum123 = Sum::Call<List123>;
    type Sum4 = Sum::Call<List4>;
    assert_defeq::<Sum123, Six>();
    assert_defeq::<Sum::Call<List::Nil<Nat::AsType>>, Zero>();
    assert_defeq::<Sum4, Four>();

    type Vec123 = Vec::lit![Nat::AsType; One, Two, Three];
    type Total123 = Total::Call<Vec123>;
    assert_defeq::<Total123, Six>();
    assert_defeq::<Total::Call<Vec::VNil<Nat::AsType>>, Zero>();

    type Head123 = FirstOf::Call<Two, Vec123>;
    assert_defeq::<Head123, One>();

    type SevenTerm = SevenLit::Call<Unit::Tt>;
    assert_defeq::<SevenTerm, Nat::lit!(7)>();
    assert_defeq::<SevenTerm, Seven>();
    assert_defeq::<Nat::Add::Call<SevenTerm, One>, Eight>();
}

#[test]
fn downstream_zfns_call_std_operations() {
    type ImpliesTT = Implies::Call<Bool::True, Bool::True>;
    type ImpliesFT = Implies::Call<Bool::False, Bool::False>;
    type ImpliesTF = Implies::Call<Bool::True, Bool::False>;
    assert_defeq::<ImpliesTT, Bool::True>();
    assert_defeq::<ImpliesFT, Bool::True>();
    assert_defeq::<ImpliesTF, Bool::False>();

    type ChosenOne = Choose::Call<Nat::AsType, Bool::True, One, Two>;
    type ChosenTwo = Choose::Call<Nat::AsType, Bool::False, One, Two>;
    assert_defeq::<ChosenOne, One>();
    assert_defeq::<ChosenTwo, Two>();

    type FlippedLT = FlippedCmp::Call<One, Two>;
    type FlippedGT = FlippedCmp::Call<Two, One>;
    assert_defeq::<FlippedLT, Ordering::Greater>();
    assert_defeq::<FlippedGT, Ordering::Less>();

    type OkFlagOk = OkFlag::Call<Result::Ok<Nat::AsType, Bool::AsType, One>>;
    type OkFlagErr = OkFlag::Call<Result::Err<Nat::AsType, Bool::AsType, Bool::True>>;
    assert_defeq::<OkFlagOk, One>();
    assert_defeq::<OkFlagErr, Zero>();

    type SuccSomeTwo = SuccSome::Call<Option::Some<Nat::AsType, Two>>;
    type SuccNone = SuccSome::Call<Option::None<Nat::AsType>>;
    assert_defeq::<SuccSomeTwo, Three>();
    assert_defeq::<SuccNone, Zero>();
}

#[test]
fn downstream_zfns_use_std_records() {
    type Swapped = SwapTwice::Call<Pair12>;
    type SwappedFst = FirstComponent::Call<Swapped>;
    type PairFst = Pair::Fst<Nat::AsType, Nat::AsType, Swapped>;
    type PairSnd = Pair::Snd<Nat::AsType, Nat::AsType, Swapped>;
    assert_defeq::<SwappedFst, One>();
    assert_defeq::<PairFst, One>();
    assert_defeq::<PairSnd, Two>();

    type DirectFst = FirstComponent::Call<Pair12>;
    assert_defeq::<DirectFst, One>();
}
