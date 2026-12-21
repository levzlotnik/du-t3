//! Core arithmetic, lists, trees, records, nested matches, and expression
//! scrutinees.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

/// Abstract parametric identity: `Concat<T, Nil<T>, L> == L`.
fn check_concat_nil_left<T: Type, L: List::Value<T>>() {
    assert_defeq::<Concat<T, List::Nil<T>, L>, L>();
}

#[test]
fn arithmetic_and_compute_block() {
    assert_defeq::<Double<Two>, Four>();
    assert_defeq::<Quadruple<Two>, Eight>();
    assert_defeq::<Add<Two, Three>, Five>();
    assert_defeq::<Mul<Two, Three>, Six>();
    assert_defeq::<AddThenDouble<Two, Three>, Ten>();
    assert_defeq::<ThreeDeep<One>, Eight>();
    assert_defeq::<DepFn<Zero>, Zero>();
    assert_defeq::<DepFn<One>, Mode::Safe>();
}

#[test]
fn polymorphic_lists_and_trees() {
    assert_defeq::<DoubleAll<List012>, List024>();
    assert_defeq::<Concat<Nat::AsType, List12, List34>, List1234>();
    assert_defeq::<DoubleConcat<Nat::AsType, List1, List2, List34>, List1234>();

    type T1 = Tree::Node<
        Nat::AsType,
        Tree::Leaf<Nat::AsType, One>,
        Tree::Node<
            Nat::AsType,
            Tree::Leaf<Nat::AsType, Two>,
            Tree::Leaf<Nat::AsType, Three>,
        >,
    >;
    type T1Mirrored = Tree::Node<
        Nat::AsType,
        Tree::Node<
            Nat::AsType,
            Tree::Leaf<Nat::AsType, Three>,
            Tree::Leaf<Nat::AsType, Two>,
        >,
        Tree::Leaf<Nat::AsType, One>,
    >;
    assert_defeq::<MirrorTree<Nat::AsType, T1>, T1Mirrored>();
}

#[test]
fn abstract_parametric_identities() {
    check_concat_nil_left::<Nat::AsType, List12>();
}

#[test]
fn zstruct_projections_swap_and_list_element() {
    assert_defeq::<Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, MyPair>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, MyPair>, List012>();

    type Swapped1 = Swap<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
    type RoundTrip1 = Swap<List::AsType<Nat::AsType>, Nat::AsType, Swapped1>;
    assert_defeq::<Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip1>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip1>, List012>();

    type Swapped2 = SwapMatch<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
    type RoundTrip2 = SwapMatch<List::AsType<Nat::AsType>, Nat::AsType, Swapped2>;
    assert_defeq::<Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip2>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip2>, List012>();

    fn check_pair_list<L: List::Value<Pair::AsType<Nat::AsType, Nat::AsType>>>() {}
    check_pair_list::<PairList>();
}

#[test]
fn zstruct_runtime_const_and_fn() {
    type FastCfg = MakeConfig<Mode::Fast>;
    type SafeCfg = MakeConfig<Mode::Safe>;

    assert_defeq::<Config::Tag<FastCfg>, Mode::Fast>();
    assert_defeq::<Config::Tag<SafeCfg>, Mode::Safe>();

    assert_eq!(<FastCfg as Config::Value>::MAX_RETRIES, 0);
    assert_eq!(<SafeCfg as Config::Value>::MAX_RETRIES, 3);
    assert_eq!(<FastCfg as Config::Value>::label(), "fast");
    assert_eq!(<SafeCfg as Config::Value>::label(), "safe");
}

#[test]
fn nested_match_smart_concat() {
    assert_defeq::<SmartConcat<Nat::AsType, NilNat, List34>, List34>();
    assert_defeq::<SmartConcat<Nat::AsType, List12, NilNat>, List12>();
    assert_defeq::<SmartConcat<Nat::AsType, List12, List34>, List1234>();
}

#[test]
fn expression_scrutinees() {
    assert_defeq::<IsDoubleZero<Zero>, Mode::Fast>();
    assert_defeq::<IsDoubleZero<One>, Mode::Safe>();
    assert_defeq::<InvertConfigMode<MakeConfig<Mode::Fast>>, Mode::Safe>();
    assert_defeq::<InvertConfigMode<MakeConfig<Mode::Safe>>, Mode::Fast>();
}
