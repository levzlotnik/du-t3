//! Core arithmetic, lists, trees, records, higher-order calls, and expression
//! scrutinees.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

/// Abstract parametric identity: `Concat<T, Nil<T>, L> == L`.
fn check_concat_nil_left<T: Type, L: List::AsTrait<T>>() {
    assert_defeq::<Concat::Call<T, List::Nil<T>, L>, L>();
}

/// Abstract higher-order identity: `ApplyOp<T, ListBinOp::Lambda<T, Second::AsTerm>, L1, L2> == L2`.
fn check_second_abstract<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>() {
    assert_defeq::<ApplyOp::Call<T, ListBinOp::Lambda<T, Second::AsTerm>, L1, L2>, L2>();
}

#[test]
fn arithmetic_and_compute_block() {
    assert_defeq::<Double::Call<Two>, Four>();
    assert_defeq::<Quadruple::Call<Two>, Eight>();
    assert_defeq::<Add::Call<Two, Three>, Five>();
    assert_defeq::<Mul::Call<Two, Three>, Six>();
    assert_defeq::<AddThenDouble::Call<Two, Three>, Ten>();
}

#[test]
fn polymorphic_lists_and_trees() {
    assert_defeq::<DoubleAll::Call<List012>, List024>();
    assert_defeq::<Concat::Call<Nat::AsType, List12, List34>, List1234>();
    assert_defeq::<DoubleConcat::Call<Nat::AsType, List1, List2, List34>, List1234>();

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
    assert_defeq::<MirrorTree::Call<Nat::AsType, T1>, T1Mirrored>();
}

#[test]
fn abstract_parametric_identities() {
    check_concat_nil_left::<Nat::AsType, List12>();
    check_second_abstract::<Nat::AsType, List12, List34>();
}

#[test]
fn zstruct_projections_swap_and_list_element() {
    assert_defeq::<Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, MyPair>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, MyPair>, List012>();

    type Swapped1 = Swap::Call<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
    type RoundTrip1 = Swap::Call<List::AsType<Nat::AsType>, Nat::AsType, Swapped1>;
    assert_defeq::<Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip1>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip1>, List012>();

    type Swapped2 = SwapMatch::Call<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
    type RoundTrip2 = SwapMatch::Call<List::AsType<Nat::AsType>, Nat::AsType, Swapped2>;
    assert_defeq::<Pair::Fst<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip2>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, List::AsType<Nat::AsType>, RoundTrip2>, List012>();

    fn check_pair_list<L: List::AsTrait<Pair::AsType<Nat::AsType, Nat::AsType>>>() {}
    check_pair_list::<PairList>();
}

#[test]
fn zstruct_runtime_const_and_fn() {
    type FastCfg = MakeConfig::Call<Mode::Fast>;
    type SafeCfg = MakeConfig::Call<Mode::Safe>;

    assert_defeq::<Config::Tag<FastCfg>, Mode::Fast>();
    assert_defeq::<Config::Tag<SafeCfg>, Mode::Safe>();

    assert_eq!(<FastCfg as Config::AsTrait>::MAX_RETRIES, 0);
    assert_eq!(<SafeCfg as Config::AsTrait>::MAX_RETRIES, 3);
    assert_eq!(<FastCfg as Config::AsTrait>::label(), "fast");
    assert_eq!(<SafeCfg as Config::AsTrait>::label(), "safe");
}

#[test]
fn higher_order_and_cross_crate_zfn_as() {
    assert_defeq::<
        ApplyOp::Call<Nat::AsType, ListBinOp::Lambda<Nat::AsType, Concat::AsTerm>, List12, List34>,
        List1234,
    >();
    assert_defeq::<
        ApplyOp::Call<Nat::AsType, ListBinOp::Lambda<Nat::AsType, Second::AsTerm>, List12, List34>,
        List34,
    >();
    assert_defeq::<
        ApplyOp::Call<Nat::AsType, ListBinOp::Lambda<Nat::AsType, RevConcat::AsTerm>, List12, List34>,
        List3412,
    >();
    assert_defeq::<
        ApplyTwice::Call<Nat::AsType, ListBinOp::Lambda<Nat::AsType, Concat::AsTerm>, List1, List2>,
        List122,
    >();
    assert_defeq::<MapNat::Call<NatOp::Lambda<Double::AsTerm>, List012>, List024>();
    assert_defeq::<MapNat::Call<NatOp::Lambda<Inc::AsTerm>, List012>, List123>();
    assert_defeq::<
        MapNat::Call<NatOp::Lambda<Inc::AsTerm>, MapNat::Call<NatOp::Lambda<Double::AsTerm>, List012>>,
        List135,
    >();
}

#[test]
fn first_class_function_stored_in_pair() {
    assert_defeq::<NatOp::Call<Pair::Fst<NatOp::AsType, NatOp::AsType, FnPair>, Two>, Four>();
    assert_defeq::<NatOp::Call<Pair::Snd<NatOp::AsType, NatOp::AsType, FnPair>, Two>, Three>();
}

#[test]
fn nested_match_inside_zfn_as() {
    assert_defeq::<SmartConcat::Call<Nat::AsType, NilNat, List34>, List34>();
    assert_defeq::<SmartConcat::Call<Nat::AsType, List12, NilNat>, List12>();
    assert_defeq::<SmartConcat::Call<Nat::AsType, List12, List34>, List1234>();
    assert_defeq::<
        ApplyOp::Call<
            Nat::AsType,
            ListBinOp::Lambda<Nat::AsType, SmartConcat::AsTerm>,
            List12,
            List34,
        >,
        List1234,
    >();
}

#[test]
fn expression_scrutinees() {
    assert_defeq::<IsDoubleZero::Call<Zero>, Mode::Fast>();
    assert_defeq::<IsDoubleZero::Call<One>, Mode::Safe>();
    assert_defeq::<InvertConfigMode::Call<MakeConfig::Call<Mode::Fast>>, Mode::Safe>();
    assert_defeq::<InvertConfigMode::Call<MakeConfig::Call<Mode::Safe>>, Mode::Fast>();
}
