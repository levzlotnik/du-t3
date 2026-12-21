//! Surface-syntax features: inferred `match` types, composable compute blocks,
//! inline struct literals, unbounded / Rust-trait parameters, explicit `where`
//! clauses, module-attached `impl Dom { ... }` blocks, and pass-through items.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

#[test]
fn inferred_match_types() {
    assert_defeq::<Triple<One>, Three>();
    assert_defeq::<Triple<Two>, Six>();
    assert_defeq::<Triple<Zero>, Zero>();

    type List3Then0 = List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Zero, NilNat>>;
    assert_defeq::<PairUp<List12>, List3Then0>();
    assert_defeq::<PairUp<List1>, List2>();
    type Seven = Nat::Succ<Six>;
    type List7Then0 = List::Cons<Nat::AsType, Seven, List::Cons<Nat::AsType, Zero, NilNat>>;
    assert_defeq::<PairUp<List34>, List7Then0>();
    assert_defeq::<PairUp<NilNat>, List::Cons<Nat::AsType, Zero, NilNat>>();
}

#[test]
fn compute_blocks_with_match_and_literal_tails() {
    assert_defeq::<BlockMatch<Zero>, Mode::Safe>();
    assert_defeq::<BlockMatch<One>, Mode::Fast>();

    assert_defeq::<Config::Tag<BlockLit<Mode::Fast>>, Mode::Fast>();
    assert_defeq::<Config::Tag<BlockLit<Mode::Safe>>, Mode::Safe>();
    assert_eq!(<BlockLit<Mode::Safe> as Config::Value>::MAX_RETRIES, 7);
    assert_eq!(<BlockLit<Mode::Safe> as Config::Value>::label(), "block");

    type Seven = Nat::Succ<Six>;
    assert_defeq::<NestedBlocks<One, Two>, Seven>();
    assert_defeq::<NestedBlocks<Zero, One>, Three>();
}

#[test]
fn inline_struct_literals() {
    type Full = MakeFull<Unit::Tt>;
    assert_defeq::<Config::Tag<Unbox<Full>>, Mode::Safe>();
    assert_eq!(<Unbox<Full> as Config::Value>::MAX_RETRIES, 2);
    assert_eq!(<Unbox<Full> as Config::Value>::label(), "inline");
    assert_defeq::<Retag<Unit::Tt>, Mode::Safe>();
    assert_defeq::<LetLit<Mode::Fast>, Mode::Safe>();
    assert_defeq::<LetLit<Mode::Safe>, Mode::Fast>();
    type Nested = Unbox<HolderItem<NestedLit<Mode::Fast>>>;
    assert_defeq::<Config::Tag<Nested>, Mode::Fast>();
    assert_eq!(<Nested as Config::Value>::label(), "nested");
    assert_defeq::<ScrutLit<Unit::Tt>, Mode::Fast>();
    type EmptyBox = Unbox<Boxed::Empty<Config::AsType>>;
    assert_defeq::<Config::Tag<EmptyBox>, Mode::Fast>();
    assert_eq!(<EmptyBox as Config::Value>::MAX_RETRIES, 9);
    assert_eq!(<EmptyBox as Config::Value>::label(), "empty");

    /// A runtime `fn` of a literal may use Rust's own `Self` (the carrier).
    fn check_runtime_self() {
        type SelfLabeled = SelfLabel<Unit::Tt>;
        assert_eq!(<SelfLabeled as Config::Value>::label(), "self");
        assert_eq!(<SelfLabeled as Config::Value>::MAX_RETRIES, 1);
    }
    check_runtime_self();
}

#[test]
fn unbounded_and_rust_trait_bounded_parameters() {
    type Wrapped = Wrap::Wrapped<Nat::AsType, u8>;
    assert_defeq::<ReWrap<Nat::AsType, Wrap::Pure<Nat::AsType>>, Wrap::Pure<Nat::AsType>>();
    assert_defeq::<ReWrap<Nat::AsType, Wrapped>, Wrapped>();
    fn check_wrap_debug<T: Type, W: Wrap::Value<T>>() {}
    check_wrap_debug::<Nat::AsType, Wrapped>();

    assert_defeq::<RingId<u32, Ring::RingNil<u32>>, Ring::RingNil<u32>>();
    type RingOf1 = Ring::RingCons<u32, bool, Ring::RingNil<u32>>;
    assert_defeq::<RingId<u32, RingOf1>, RingOf1>();
    fn check_ring_debug<K: core::fmt::Debug, R: Ring::Value<K>>() {}
    check_ring_debug::<u32, RingOf1>();

    type HolderOfBool = MakeWrapHolder<u32, bool>;
    assert_eq!(<HolderOfBool as WrapHolder::Value<u32, bool>>::WIDTH, 4);
    fn check_holder_debug<T, E: core::fmt::Debug, H: WrapHolder::Value<T, E>>() {}
    check_holder_debug::<u32, bool, HolderOfBool>();
    let passed = <HolderOfBool as WrapHolder::Value<u32, bool>>::pass_through(7u32, true);
    assert_eq!(passed, (7u32, true));
}

#[test]
fn explicit_where_clauses() {
    assert_defeq::<AddZeroId<One>, One>();
    assert_defeq::<Cloned<One>, Two>();
    assert_defeq::<SumTo<Two>, Three>();

    type R = MakeRefined<u8>;
    assert_eq!(<R as Refined::Value<u8>>::CAP, 4);
    fn check_debug<D: core::fmt::Debug>() {}
    check_debug::<Refined::Item<u8, R>>();

    assert_defeq::<Refinement::Note<Mode::Safe, MakeRefinement<Unit::Tt>>, Zero>();

    /// `zstruct` `where` clause naming a `zfn` call, discharged at a concrete
    /// call site.
    type DoubledAtZero = MakeDoubled<Unit::Tt>;
    assert_defeq::<Doubled::Note<Nat::Zero, DoubledAtZero>, Zero>();
}

#[test]
fn unbounded_captures_in_compute_blocks() {
    type PureNat = Wrap::Pure<Nat::AsType>;
    type RingNilU8 = Ring::RingNil<u8>;
    assert_defeq::<BlockUnbounded<Nat::AsType, u8, RingNilU8>, PureNat>();

    /// The unbounded `U` and the Rust-trait-bounded `K` ride as ordinary
    /// generic parameters of the block, so the function is abstract in both.
    fn check_block_abstract<U, K: core::fmt::Debug, R: Ring::Value<K>, W: Wrap::Value<U>>() {}
    fn block_is_pure<U, K: core::fmt::Debug, R: Ring::Value<K>>()
    where
        BlockUnbounded<U, K, R>: IsDefEq<Wrap::Pure<U>>,
    {
    }
    check_block_abstract::<Nat::AsType, u8, RingNilU8, PureNat>();
    block_is_pure::<Nat::AsType, u8, RingNilU8>();
}

#[test]
fn impl_dom_blocks_and_builtin_literals() {
    fn check_nat_literals() {
        assert_defeq::<Nat::lit!(0), Zero>();
        assert_defeq::<Nat::lit!(1), One>();
        assert_defeq::<Nat::lit!(4), Four>();
        assert_defeq::<Nat::Doubled, Four>();
    }
    check_nat_literals();

    fn check_receiver_zfns() {
        assert_defeq::<Nat::Add<Two, Three>, Five>();
        assert_defeq::<Nat::Add<Zero, Four>, Four>();
        assert_defeq::<Nat::AddOne<Two>, Three>();
        assert_defeq::<Nat::Next<Three>, Four>();
    }
    check_receiver_zfns();

    fn check_pass_through() {
        assert_eq!(Nat::to_usize::<Nat::lit!(4)>(), 4);
        assert_eq!(Nat::to_usize::<Zero>(), 0);
        assert_eq!(Nat::NAME, "Nat");
    }
    check_pass_through();

    fn check_fin<I: Fin::Value<N = Five>>() {}
    check_fin::<Fin::lit!(0 below 5)>();
    check_fin::<Fin::lit!(2 below 5)>();
    check_fin::<Fin::lit!(4 below 5)>();
    assert_defeq::<Fin::lit!(0 below 1), Fin::FZero<Zero>>();
    assert_defeq::<Fin::lit!(2 below 5), Fin::FSucc<Fin::FSucc<Fin::FZero<Two>>>>();

    fn check_vec_receiver() {
        assert_defeq::<du_t3_corpus::Vec::VLength<Nat::AsType, Vec12>, Two>();
        assert_defeq::<du_t3_corpus::Vec::VIsEmpty<Nat::AsType, VNilNat>, Mode::Fast>();
        assert_defeq::<du_t3_corpus::Vec::VIsEmpty<Nat::AsType, Vec12>, Mode::Safe>();
        assert_defeq::<du_t3_corpus::Vec::VHead<Nat::AsType, One, Vec12>, One>();
        assert_defeq::<du_t3_corpus::Vec::VHead<Nat::AsType, Zero, Vec1>, One>();
    }
    check_vec_receiver();

    type Swapped = Pair::Swap<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
    type SwappedMatch = Pair::SwapMatch<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;

    fn check_pair_receiver() {
        assert_defeq::<Pair::Fst<List::AsType<Nat::AsType>, Nat::AsType, Swapped>, List012>();
        assert_defeq::<Pair::Snd<List::AsType<Nat::AsType>, Nat::AsType, Swapped>, One>();
        assert_defeq::<Pair::Fst<List::AsType<Nat::AsType>, Nat::AsType, SwappedMatch>, List012>();
        assert_defeq::<Pair::Snd<List::AsType<Nat::AsType>, Nat::AsType, SwappedMatch>, One>();
    }
    check_pair_receiver();

    fn check_carrier_name() {
        assert_eq!(<MyPair as Pair::CarrierName>::NAME, "Pair");
    }
    check_carrier_name();

    fn check_local_domain() {
        type True = Bool::tt!();
        assert_defeq::<True, Bool::Tt>();
        assert_eq!(Bool::TT_NAME, "Tt");
        assert_defeq::<Bool::Not<Bool::Tt>, Bool::Ff>();
        assert_defeq::<Bool::Not<Bool::Ff>, Bool::Tt>();
        assert_defeq::<Bool::And<Bool::Tt, Bool::Ff>, Bool::Ff>();
        assert_defeq::<Bool::And<Bool::Ff, Bool::Tt>, Bool::Ff>();
        assert_defeq::<Bool::And<Bool::Tt, Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::Or<Bool::Tt, Bool::Ff>, Bool::Tt>();
        assert_defeq::<Bool::Or<Bool::Ff, Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::OnlyTrue<Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::OnlyTrueNot<Bool::Tt>, Bool::Ff>();
    }
    check_local_domain();
}

#[test]
fn pass_through_consts_with_operators_and_braces() {
    fn check_consts() {
        assert_eq!(Nat::MASK, 16);
        assert_eq!(Nat::BLOCK, 8);
        assert_eq!(Nat::SHIFTED_MASK, 33);
        assert_eq!(Nat::PAIR, (16u8, true));
        assert!(Nat::ORDERED);
        assert_eq!(Nat::LOW, 3);
        assert_eq!(Nat::size_of::<u32>(), 4);
        assert_eq!(Nat::size_of_val(&Nat::HIGH), 1);
        assert_eq!(unsafe { Nat::unsafe_id(7) }, 7);
        assert_eq!(Nat::extern_id(9), 9);
    }
    check_consts();
}

#[test]
fn inline_struct_literal_with_type_arguments() {
    type Boxed12 = BoxPair<One, List12>;
    assert_defeq::<BoxedFst<Boxed12>, One>();
    assert_defeq::<BoxedSnd<Boxed12>, List12>();
    type BoxedEmpty = Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>;
    assert_defeq::<BoxedFst<BoxedEmpty>, Zero>();
    assert_defeq::<BoxedSnd<BoxedEmpty>, NilNat>();
}

#[test]
fn top_level_let_in_zfn_bodies() {
    type Seven = Nat::Succ<Six>;
    assert_defeq::<TopLetExpr<One, Two>, Seven>();
    assert_defeq::<TopLetExpr<Zero, One>, Three>();

    assert_defeq::<TopLetUseMatch<Zero>, One>();
    assert_defeq::<TopLetUseMatch<Two>, Five>();

    assert_defeq::<Counter::AdvanceTwice<Counter::Tick<One>>, Three>();
    assert_defeq::<Counter::DoubleIfNonZero<Counter::Tick<Zero>>, Zero>();
    assert_defeq::<Counter::DoubleIfNonZero<Counter::Tick<Three>>, Six>();
}
