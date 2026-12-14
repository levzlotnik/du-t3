//! Surface-syntax features: inferred `match` types, composable compute blocks,
//! inline struct literals, unbounded / Rust-trait parameters, explicit `where`
//! clauses, module-attached `impl Dom { ... }` blocks, and pass-through items.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

#[test]
fn inferred_match_types() {
    assert_defeq::<Triple::Call<One>, Three>();
    assert_defeq::<Triple::Call<Two>, Six>();
    assert_defeq::<Triple::Call<Zero>, Zero>();

    type List3Then0 = List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Zero, NilNat>>;
    assert_defeq::<PairUp::Call<List12>, List3Then0>();
    assert_defeq::<PairUp::Call<List1>, List2>();
    type Seven = Nat::Succ<Six>;
    type List7Then0 = List::Cons<Nat::AsType, Seven, List::Cons<Nat::AsType, Zero, NilNat>>;
    assert_defeq::<PairUp::Call<List34>, List7Then0>();
    assert_defeq::<PairUp::Call<NilNat>, List::Cons<Nat::AsType, Zero, NilNat>>();
}

#[test]
fn compute_blocks_with_match_and_literal_tails() {
    assert_defeq::<BlockMatch::Call<Zero>, Mode::Safe>();
    assert_defeq::<BlockMatch::Call<One>, Mode::Fast>();

    assert_defeq::<Config::Tag<BlockLit::Call<Mode::Fast>>, Mode::Fast>();
    assert_defeq::<Config::Tag<BlockLit::Call<Mode::Safe>>, Mode::Safe>();
    assert_eq!(<BlockLit::Call<Mode::Safe> as Config::AsTrait>::MAX_RETRIES, 7);
    assert_eq!(<BlockLit::Call<Mode::Safe> as Config::AsTrait>::label(), "block");

    type Seven = Nat::Succ<Six>;
    assert_defeq::<NestedBlocks::Call<One, Two>, Seven>();
    assert_defeq::<NestedBlocks::Call<Zero, One>, Three>();
}

#[test]
fn inline_struct_literals() {
    type Full = MakeFull::Call<Unit::Tt>;
    assert_defeq::<Config::Tag<Unbox::Call<Full>>, Mode::Safe>();
    assert_eq!(<Unbox::Call<Full> as Config::AsTrait>::MAX_RETRIES, 2);
    assert_eq!(<Unbox::Call<Full> as Config::AsTrait>::label(), "inline");
    assert_defeq::<Retag::Call<Unit::Tt>, Mode::Safe>();
    assert_defeq::<LetLit::Call<Mode::Fast>, Mode::Safe>();
    assert_defeq::<LetLit::Call<Mode::Safe>, Mode::Fast>();
    type Nested = Unbox::Call<HolderItem::Call<NestedLit::Call<Mode::Fast>>>;
    assert_defeq::<Config::Tag<Nested>, Mode::Fast>();
    assert_eq!(<Nested as Config::AsTrait>::label(), "nested");
    assert_defeq::<ScrutLit::Call<Unit::Tt>, Mode::Fast>();
    type EmptyBox = Unbox::Call<Boxed::Empty<Config::AsType>>;
    assert_defeq::<Config::Tag<EmptyBox>, Mode::Fast>();
    assert_eq!(<EmptyBox as Config::AsTrait>::MAX_RETRIES, 9);
    assert_eq!(<EmptyBox as Config::AsTrait>::label(), "empty");

    /// A runtime `fn` of a literal may use Rust's own `Self` (the carrier).
    fn check_runtime_self() {
        type SelfLabeled = SelfLabel::Call<Unit::Tt>;
        assert_eq!(<SelfLabeled as Config::AsTrait>::label(), "self");
        assert_eq!(<SelfLabeled as Config::AsTrait>::MAX_RETRIES, 1);
    }
    check_runtime_self();
}

#[test]
fn unbounded_and_rust_trait_bounded_parameters() {
    type Wrapped = Wrap::Wrapped<Nat::AsType, u8>;
    assert_defeq::<ReWrap::Call<Nat::AsType, Wrap::Pure<Nat::AsType>>, Wrap::Pure<Nat::AsType>>();
    assert_defeq::<ReWrap::Call<Nat::AsType, Wrapped>, Wrapped>();
    fn check_wrap_debug<T: Type, W: Wrap::AsTrait<T>>() {}
    check_wrap_debug::<Nat::AsType, Wrapped>();

    assert_defeq::<UseRingOp::Call<u32, Ring::RingNil<u32>>, Ring::RingNil<u32>>();
    type RingOf1 = Ring::RingCons<u32, bool, Ring::RingNil<u32>>;
    assert_defeq::<UseRingOp::Call<u32, RingOf1>, RingOf1>();
    fn check_ring_debug<K: core::fmt::Debug, R: Ring::AsTrait<K>>() {}
    check_ring_debug::<u32, RingOf1>();

    type HolderOfBool = MakeWrapHolder::Call<u32, bool>;
    assert_eq!(<HolderOfBool as WrapHolder::AsTrait<u32, bool>>::WIDTH, 4);
    fn check_holder_debug<T, E: core::fmt::Debug, H: WrapHolder::AsTrait<T, E>>() {}
    check_holder_debug::<u32, bool, HolderOfBool>();
    let passed = <HolderOfBool as WrapHolder::AsTrait<u32, bool>>::pass_through(7u32, true);
    assert_eq!(passed, (7u32, true));
}

#[test]
fn explicit_where_clauses() {
    assert_defeq::<AddZeroId::Call<One>, One>();
    assert_defeq::<Cloned::Call<One>, Two>();
    assert_defeq::<SumTo::Call<Two>, Three>();
    type Cloned8 = UseMkCloned::Call<u8>;
    assert_defeq::<Config::Tag<Cloned8>, Mode::Safe>();
    assert_eq!(<Cloned8 as Config::AsTrait>::label(), "cloned");

    type R = MakeRefined::Call<u8>;
    assert_eq!(<R as Refined::AsTrait<u8>>::CAP, 4);
    fn check_debug<D: core::fmt::Debug>() {}
    check_debug::<Refined::Item<u8, R>>();

    assert_defeq::<
        Refinement::Note<Mode::Safe, MakeRefinement::Call<Unit::Tt>>,
        Zero,
    >();

    /// `zstruct` `where` clause naming a `zfn` call, discharged at a concrete
    /// call site.
    type DoubledAtZero = MakeDoubled::Call<Unit::Tt>;
    assert_defeq::<Doubled::Note<Nat::Zero, DoubledAtZero>, Zero>();
}

#[test]
fn unbounded_captures_in_compute_blocks() {
    type PureNat = Wrap::Pure<Nat::AsType>;
    type RingNilU8 = Ring::RingNil<u8>;
    assert_defeq::<BlockUnbounded::Call<Nat::AsType, u8, RingNilU8>, PureNat>();

    /// The unbounded `U` and the Rust-trait-bounded `K` ride as ordinary
    /// generic parameters of the block, so the function is abstract in both.
    fn check_block_abstract<U, K: core::fmt::Debug, R: Ring::AsTrait<K>, W: Wrap::AsTrait<U>>() {}
    fn block_is_pure<U, K: core::fmt::Debug, R: Ring::AsTrait<K>>()
    where
        BlockUnbounded::Call<U, K, R>: IsDefEq<Wrap::Pure<U>>,
    {
    }
    check_block_abstract::<Nat::AsType, u8, RingNilU8, PureNat>();
    block_is_pure::<Nat::AsType, u8, RingNilU8>();
}

#[test]
fn impl_dom_blocks_and_builtin_literals() {
    /// `Nat::lit!` (a `pub macro_rules!`, used here across crates) and the
    /// crate-internal `Nat::double_lit!` through its exported type alias.
    fn check_nat_literals() {
        assert_defeq::<Nat::lit!(0), Zero>();
        assert_defeq::<Nat::lit!(1), One>();
        assert_defeq::<Nat::lit!(4), Four>();
        assert_defeq::<Nat::Doubled, Four>();
    }
    check_nat_literals();

    /// Associated `zfn`s taking the receiver as `Self`.
    fn check_receiver_zfns() {
        assert_defeq::<Nat::Add::Call<Two, Three>, Five>();
        assert_defeq::<Nat::Add::Call<Zero, Four>, Four>();
        assert_defeq::<Nat::AddOne::Call<Two>, Three>();
    }
    check_receiver_zfns();

    /// An associated `zfn` attached to `NatOp` keeps its first-class `AsTerm`.
    fn check_receiver_zfn_as() {
        assert_defeq::<Nat::Next::Call<Three>, Four>();
        assert_defeq::<NatOp::Call<NatOp::Lambda<Nat::Next::AsTerm>, Two>, Three>();
        assert_defeq::<
            MapNat::Call<NatOp::Lambda<Nat::Next::AsTerm>, List012>,
            List::Cons<
                Nat::AsType,
                One,
                List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Three, NilNat>>,
            >,
        >();
    }
    check_receiver_zfn_as();

    /// Pass-through Rust items: a trait, trait impls, a function, and a const.
    fn check_pass_through() {
        assert_eq!(Nat::to_usize::<Nat::lit!(4)>(), 4);
        assert_eq!(Nat::to_usize::<Zero>(), 0);
        assert_eq!(Nat::NAME, "Nat");
    }
    check_pass_through();

    /// `Fin::lit!(i below n)` through the `builtin_fin_lit!` builtin.
    fn check_fin<I: Fin::AsTrait<N = Five>>() {}
    check_fin::<Fin::lit!(0 below 5)>();
    check_fin::<Fin::lit!(2 below 5)>();
    check_fin::<Fin::lit!(4 below 5)>();
    assert_defeq::<Fin::lit!(0 below 1), Fin::FZero<Zero>>();
    assert_defeq::<Fin::lit!(2 below 5), Fin::FSucc<Fin::FSucc<Fin::FZero<Two>>>>();

    /// `Self::N` on a parameterized `impl`, an indexed receiver match, and
    /// the refined receiver `Self<N = Nat::Succ<K>>`.
    fn check_vec_receiver() {
        assert_defeq::<du_t3_corpus::Vec::VLength::Call<Nat::AsType, Vec12>, Two>();
        assert_defeq::<du_t3_corpus::Vec::VIsEmpty::Call<Nat::AsType, VNilNat>, Mode::Fast>();
        assert_defeq::<du_t3_corpus::Vec::VIsEmpty::Call<Nat::AsType, Vec12>, Mode::Safe>();
        assert_defeq::<du_t3_corpus::Vec::VHead::Call<Nat::AsType, One, Vec12>, One>();
        assert_defeq::<du_t3_corpus::Vec::VHead::Call<Nat::AsType, Zero, Vec1>, One>();
    }
    check_vec_receiver();

    type Swapped = Pair::Swap::Call<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;
    type SwappedMatch = Pair::SwapMatch::Call<Nat::AsType, List::AsType<Nat::AsType>, MyPair>;

    /// `impl` on a `zstruct`: struct literals and a match on the receiver.
    fn check_pair_receiver() {
        assert_defeq::<
            Pair::Fst<List::AsType<Nat::AsType>, Nat::AsType, Swapped>,
            List012,
        >();
        assert_defeq::<Pair::Snd<List::AsType<Nat::AsType>, Nat::AsType, Swapped>, One>();
        assert_defeq::<
            Pair::Fst<List::AsType<Nat::AsType>, Nat::AsType, SwappedMatch>,
            List012,
        >();
        assert_defeq::<
            Pair::Snd<List::AsType<Nat::AsType>, Nat::AsType, SwappedMatch>,
            One,
        >();
    }
    check_pair_receiver();

    /// The pass-through trait impl applies to the data carrier.
    fn check_carrier_name() {
        assert_eq!(<MyPair as Pair::CarrierName>::NAME, "Pair");
    }
    check_carrier_name();

    /// A domain with attached items declared in this crate: two `impl`
    /// blocks merge, `Self` works in each, and the macros resolve by path.
    fn check_local_domain() {
        type True = Bool::tt!();
        assert_defeq::<True, Bool::Tt>();
        assert_eq!(Bool::TT_NAME, "Tt");
        assert_defeq::<Bool::Not::Call<Bool::Tt>, Bool::Ff>();
        assert_defeq::<Bool::Not::Call<Bool::Ff>, Bool::Tt>();
        assert_defeq::<Bool::And::Call<Bool::Tt, Bool::Ff>, Bool::Ff>();
        assert_defeq::<Bool::And::Call<Bool::Ff, Bool::Tt>, Bool::Ff>();
        assert_defeq::<Bool::And::Call<Bool::Tt, Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::Or::Call<Bool::Tt, Bool::Ff>, Bool::Tt>();
        assert_defeq::<Bool::Or::Call<Bool::Ff, Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::OnlyTrue::Call<Bool::Tt>, Bool::Tt>();
        assert_defeq::<Bool::OnlyTrueNot::Call<Bool::Tt>, Bool::Ff>();
    }
    check_local_domain();

    /// An inferred `match Self` under the compound receiver bound
    /// `Self: Bool::AsTrait + TypeCheck<Bool::AsType>`.
    fn check_compound_self_bound() {
        assert_defeq::<Bool::OnlyTrueNot::Call<Bool::Tt>, Bool::Ff>();
    }
    check_compound_self_bound();
}

#[test]
fn pass_through_consts_with_operators_and_braces() {
    /// Pass-through constants keep their shift operators and brace
    /// initializers intact across crates.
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
    /// An inline struct literal whose type arguments are spelled out builds
    /// a `Pair` inside a constructor; the box is opened by narrowing the
    /// payload to the pair's point judgement.
    type Boxed12 = BoxPair::Call<One, List12>;
    assert_defeq::<BoxedFst::Call<Boxed12>, One>();
    assert_defeq::<BoxedSnd::Call<Boxed12>, List12>();
    type BoxedEmpty = Boxed::Empty<Pair::AsType<Nat::AsType, List::AsType<Nat::AsType>>>;
    assert_defeq::<BoxedFst::Call<BoxedEmpty>, Zero>();
    assert_defeq::<BoxedSnd::Call<BoxedEmpty>, NilNat>();
}

#[test]
fn top_level_let_in_zfn_bodies() {
    type Seven = Nat::Succ<Six>;
    assert_defeq::<TopLetExpr::Call<One, Two>, Seven>();
    assert_defeq::<TopLetExpr::Call<Zero, One>, Three>();

    assert_defeq::<TopLetUseMatch::Call<Zero>, One>();
    assert_defeq::<TopLetUseMatch::Call<Two>, Five>();

    assert_defeq::<Counter::AdvanceTwice::Call<Counter::Tick<One>>, Three>();
    assert_defeq::<Counter::DoubleIfNonZero::Call<Counter::Tick<Zero>>, Zero>();
    assert_defeq::<Counter::DoubleIfNonZero::Call<Counter::Tick<Three>>, Six>();
}
