//! Passing end-to-end integration tests for `du-t3-corpus`, compiled as a
//! separate downstream crate to exercise cross-crate visibility, RFC 2451
//! orphan safety (`RevConcat`), definitional equality, runtime `zstruct`
//! items, higher-order application, expression scrutinees, abstract
//! parametric checks, inferred `match` types, composable compute-block tails,
//! inline struct literals, unbounded / Rust-trait-bounded parameters (as
//! compute-block captures included), an ATB-indexed `zenum` with an unbounded
//! index, explicit `where` clauses, module-attached `impl Dom { ... }` blocks
//! (macros, associated `zfn`s with `Self`, pass-through Rust items), the
//! builtin literal macros, pass-through constants with shift operators and
//! brace initializers, matches on indexed GADTs whose fields are bounded by
//! another domain's `AsTrait`, and inline struct literals with explicit type
//! arguments.
//!
//! Uses only the `du-t3` facade (`du_t3::setup!();` + `du_t3::program!`) and
//! carries no crate-level `#![allow(...)]`.

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    /// Cross-crate implementation of `du_t3_corpus::ListBinOp` via ad-hoc attachment.
    zfn RevConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        Concat::Call<T, L2, L1>
    }
    impl<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>
        RevConcat<T, L1, L2> as ListBinOp<T = T>(L1, L2);

    /// Cross-crate named partial-application attachment: `AddOne(N) = Add(1, N)` as `NatOp`.
    impl<N: Nat::AsTrait> AddOne = Add<Nat::Succ<Nat::Zero>, N> as NatOp(N);
}

du_t3::program! {
    /// A two-element Boolean domain local to this test crate.
    zenum Bool {
        Tt,
        Ff,
    }

    impl Bool {
        /// Negation on the receiver.
        zfn Not<Self>: Bool::AsTrait {
            use Bool::intro::*;
            match Self {
                Tt => Ff,
                Ff => Tt,
            }
        }

        /// Conjunction with the receiver as the left operand.
        zfn And<Self, Other: Bool::AsTrait>: Bool::AsTrait {
            use Bool::intro::*;
            match Self {
                Ff => Ff,
                Tt => Other,
            }
        }

        /// Literal macro exported from a test-crate domain.
        pub macro_rules! tt {
            () => { Bool::Tt };
        }

        /// The name of the true constructor.
        pub const TT_NAME: &'static str = "Tt";
    }

    /// A second `impl` block for the same domain, merged in declaration order.
    impl Bool {
        /// Disjunction with the receiver as the left operand.
        zfn Or<Self, Other: Bool::AsTrait>: Bool::AsTrait {
            match Self {
                Bool::Tt => Bool::Tt,
                Bool::Ff => Other,
            }
        }

        /// Only callable on `Tt`: an explicit receiver bound replaces the
        /// default one, so it spells out the point judgement itself.
        zfn OnlyTrue<Self: Bool::AsTrait + IsDefEq<Bool::Tt>>: Bool::AsTrait {
            Self
        }

        /// A compound receiver bound with an inferred `match Self`: the match
        /// picks the `Bool::AsTrait` conjunct out of
        /// `Bool::AsTrait + TypeCheck<Bool::AsType>`.
        zfn OnlyTrueNot<Self: Bool::AsTrait + TypeCheck<Bool::AsType>>: Bool::AsTrait {
            match Self {
                Bool::Tt => Bool::Ff,
                Bool::Ff => Bool::Tt,
            }
        }
    }

    /// A GADT indexed by an ATB-bound `Type`, whose payload is checked at the
    /// `Nat` type former the index is fixed to.
    zenum OfType: <T: Type> -> Type {
        Of<X: TypeCheck<Nat::AsType>> => OfType::AsTrait<T = Nat::AsType>,
    }

    /// Reads an `OfType`: the arm field `X: Nat::AsTrait` narrows against the
    /// ATB-bound `T = Nat::AsType`, so the witness restates
    /// `TypeCheck<Nat::AsType>`.
    zfn OfTypeTag<O: OfType::AsTrait<T = Nat::AsType>>: Bool::AsTrait {
        use OfType::intro::*;
        match O as OfType::AsTrait<T: Type = Nat::AsType> {
            Of<X: Nat::AsTrait> => Bool::Tt,
        }
    }
}

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type Three = Nat::Succ<Two>;
type Four = Nat::Succ<Three>;
type Five = Nat::Succ<Four>;
type Six = Nat::Succ<Five>;
type Eight = Nat::Succ<Nat::Succ<Six>>;
type Ten = Nat::Succ<Nat::Succ<Eight>>;

type NilNat = List::Nil<Nat::AsType>;
type List1 = List::Cons<Nat::AsType, One, NilNat>;
type List2 = List::Cons<Nat::AsType, Two, NilNat>;
type List12 = List::Cons<Nat::AsType, One, List2>;
type List34 = List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Four, NilNat>>;
type List1234 = List::Cons<
    Nat::AsType,
    One,
    List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Four, NilNat>>>,
>;
type List3412 = List::Cons<
    Nat::AsType,
    Three,
    List::Cons<Nat::AsType, Four, List::Cons<Nat::AsType, One, List::Cons<Nat::AsType, Two, NilNat>>>,
>;
type List122 = List::Cons<Nat::AsType, One, List::Cons<Nat::AsType, Two, List2>>;
type List012 = List::Cons<Nat::AsType, Zero, List12>;
type List024 = List::Cons<
    Nat::AsType,
    Zero,
    List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Four, NilNat>>,
>;
type List123 = List::Cons<
    Nat::AsType,
    One,
    List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Three, NilNat>>,
>;
type List135 = List::Cons<
    Nat::AsType,
    One,
    List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Five, NilNat>>,
>;

/// A concrete `Pair<Nat, List<Nat>>` interface witness.
struct MyPairWitness;
impl Pair::Interface<Nat::AsType, List::AsType<Nat::AsType>> for MyPairWitness {
    type Fst = One;
    type Snd = List012;
}
type MyPair = Pair::Data<Nat::AsType, List::AsType<Nat::AsType>, MyPairWitness>;

/// A `Pair` storing two first-class `NatOp` functions.
struct FnPairWitness;
impl Pair::Interface<NatOp::AsType, NatOp::AsType> for FnPairWitness {
    type Fst = NatOp::Lambda<Double::AsTerm>;
    type Snd = NatOp::Lambda<Inc::AsTerm>;
}
type FnPair = Pair::Data<NatOp::AsType, NatOp::AsType, FnPairWitness>;

/// A `Pair<Nat, Nat>` stored inside a `List`.
struct NatPairWitness;
impl Pair::Interface<Nat::AsType, Nat::AsType> for NatPairWitness {
    type Fst = One;
    type Snd = Two;
}
type NatPair = Pair::Data<Nat::AsType, Nat::AsType, NatPairWitness>;
type PairList = List::Cons<
    Pair::AsType<Nat::AsType, Nat::AsType>,
    NatPair,
    List::Nil<Pair::AsType<Nat::AsType, Nat::AsType>>,
>;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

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

type VNilNat = du_t3_corpus::Vec::VNil<Nat::AsType>;
type Vec1 = du_t3_corpus::Vec::VCons<Nat::AsType, One, VNilNat>;
type Vec2 = du_t3_corpus::Vec::VCons<Nat::AsType, Two, VNilNat>;
type Vec12 = du_t3_corpus::Vec::VCons<Nat::AsType, One, Vec2>;
type Vec34 = du_t3_corpus::Vec::VCons<
    Nat::AsType,
    Three,
    du_t3_corpus::Vec::VCons<Nat::AsType, Four, VNilNat>,
>;
type Vec1234 = du_t3_corpus::Vec::VCons<
    Nat::AsType,
    One,
    du_t3_corpus::Vec::VCons<
        Nat::AsType,
        Two,
        du_t3_corpus::Vec::VCons<
            Nat::AsType,
            Three,
            du_t3_corpus::Vec::VCons<Nat::AsType, Four, VNilNat>,
        >,
    >,
>;
type Vec012 = du_t3_corpus::Vec::VCons<Nat::AsType, Zero, Vec12>;
type Vec024 = du_t3_corpus::Vec::VCons<
    Nat::AsType,
    Zero,
    du_t3_corpus::Vec::VCons<
        Nat::AsType,
        Two,
        du_t3_corpus::Vec::VCons<Nat::AsType, Four, VNilNat>,
    >,
>;

#[test]
fn indexed_vec_operations_and_noconfusion() {
    assert_defeq::<VecDoubleAll::Call<Vec012>, Vec024>();
    assert_defeq::<VecSum::Call<Vec12>, Three>();
    assert_defeq::<VecAppend::Call<Nat::AsType, Vec12, Vec34>, Vec1234>();
    assert_defeq::<DoubleVecAppend::Call<Nat::AsType, Vec1, Vec2, Vec34>, Vec1234>();

    /// Parametric identity: `VecAppend<T, VNil<T>, V2> == V2`.
    fn check_vec_append_nil<T: Type, V2: du_t3_corpus::Vec::AsTrait<T>>() {
        assert_defeq::<VecAppend::Call<T, du_t3_corpus::Vec::VNil<T>, V2>, V2>();
    }
    check_vec_append_nil::<Nat::AsType, Vec34>();

    assert_defeq::<VecHead::Call<Nat::AsType, One, Vec12>, One>();
    assert_defeq::<VecTail::Call<Nat::AsType, One, Vec12>, Vec2>();

    type Zipped = VecZip::Call<Nat::AsType, Nat::AsType, Vec12, Vec34>;
    type ZHead = VecHead::Call<Pair::AsType<Nat::AsType, Nat::AsType>, One, Zipped>;
    type ZTail = VecTail::Call<Pair::AsType<Nat::AsType, Nat::AsType>, One, Zipped>;
    type ZTailHead = VecHead::Call<Pair::AsType<Nat::AsType, Nat::AsType>, Zero, ZTail>;
    assert_defeq::<Pair::Fst<Nat::AsType, Nat::AsType, ZHead>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, Nat::AsType, ZHead>, Three>();
    assert_defeq::<Pair::Fst<Nat::AsType, Nat::AsType, ZTailHead>, Two>();
    assert_defeq::<Pair::Snd<Nat::AsType, Nat::AsType, ZTailHead>, Four>();

    type ListOfVec2 = List::Cons<
        du_t3_corpus::Vec::AsType<Nat::AsType, Two>,
        Vec12,
        List::Nil<du_t3_corpus::Vec::AsType<Nat::AsType, Two>>,
    >;
    fn check_vec_list<L: List::AsTrait<du_t3_corpus::Vec::AsType<Nat::AsType, Two>>>() {}
    check_vec_list::<ListOfVec2>();
}

#[test]
fn indexed_fin_eq_expr_and_void() {
    fn check_fin2<I: Fin::AsTrait<N = Two>>() {}
    check_fin2::<Fin::FZero<One>>();
    check_fin2::<Fin::FSucc<Fin::FZero<Zero>>>();

    type Refl2 = du_t3_corpus::Eq::Refl<Nat::AsType, Two>;
    assert_defeq::<EqSym::Call<Nat::AsType, Refl2>, Refl2>();
    assert_defeq::<EqTrans::Call<Nat::AsType, Refl2, Refl2>, Refl2>();

    fn check_eq_parametric<
        T: Type,
        X: TypeCheck<T>,
        P2: du_t3_corpus::Eq::AsTrait<T, A = X>,
    >() {
        assert_defeq::<EqSym::Call<T, du_t3_corpus::Eq::Refl<T, X>>, du_t3_corpus::Eq::Refl<T, X>>();
        assert_defeq::<EqTrans::Call<T, du_t3_corpus::Eq::Refl<T, X>, P2>, P2>();
    }
    check_eq_parametric::<Nat::AsType, Two, Refl2>();

    fn check_nat_expr<E: du_t3_corpus::Expr::AsTrait<T = Nat::AsType>>() {}
    fn check_mode_expr<E: du_t3_corpus::Expr::AsTrait<T = Mode::AsType>>() {}
    check_nat_expr::<
        du_t3_corpus::Expr::AddExpr<
            du_t3_corpus::Expr::LitNat<Two>,
            du_t3_corpus::Expr::LitNat<Three>,
        >,
    >();
    check_mode_expr::<du_t3_corpus::Expr::LitMode<Mode::Fast>>();

    #[allow(dead_code)]
    fn check_void<T: Type, V: Void::AsTrait>()
    where
        FromVoid::Call<T, V>: TypeCheck<T>,
        Void::Absurd<T, V>: TypeCheck<T>,
    {
    }
}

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
fn indexed_zenum_with_unbounded_index() {
    type Boxed = TagBox::Tagged<Nat::AsType, Mode::AsType>;
    assert_defeq::<TagBoxId::Call<Nat::AsType, Boxed>, Boxed>();

    /// The unbounded `Tag` index is inhabited by an arbitrary type-level value.
    fn check_box<B: TagBox::AsTrait<Nat::AsType, Tag = Mode::AsType>>() {}
    check_box::<Boxed>();

    assert_defeq::<TagBoxId::Call<Nat::AsType, TagBoxId::Call<Nat::AsType, Boxed>>, Boxed>();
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
            List::Cons<Nat::AsType, One, List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Three, NilNat>>>,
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
fn atb_bound_type_index_narrowing() {
    /// The arm field `X: Nat::AsTrait` narrows against the ATB-bound
    /// `T = Nat::AsType`, so the witness restates `TypeCheck<Nat::AsType>`.
    type OfZero = OfType::Of<Nat::Zero>;
    assert_defeq::<OfTypeTag::Call<OfZero>, Bool::Tt>();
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
fn matches_on_gadts_with_astrait_bounded_fields() {
    /// A match on `Fin`, whose `FZero` field is bounded by another domain's
    /// `AsTrait`, counts the `FSucc` layers of a bounded index.
    type ThirdOfFive = Fin::lit!(2 below 5);
    type FirstOfOne = Fin::lit!(0 below 1);
    assert_defeq::<FinDepth::Call<ThirdOfFive>, Two>();
    assert_defeq::<FinDepth::Call<FirstOfOne>, Zero>();
    assert_defeq::<FinDepth::Call<Fin::FSucc<Fin::FSucc<Fin::FSucc<Fin::FZero<Zero>>>>>, Three>();

    /// A match on the index-`Type` GADT `Expr` reads fields bounded by
    /// `Nat::AsTrait` and `Mode::AsTrait`, and recurses at a concrete index.
    type SafeExpr = du_t3_corpus::Expr::LitMode<Mode::Safe>;
    type FastExpr = du_t3_corpus::Expr::LitMode<Mode::Fast>;
    type OneExpr = du_t3_corpus::Expr::LitNat<One>;
    type SumExpr = du_t3_corpus::Expr::AddExpr<
        du_t3_corpus::Expr::LitNat<One>,
        du_t3_corpus::Expr::LitNat<Two>,
    >;
    assert_defeq::<ExprTag::Call<SafeExpr>, Mode::Safe>();
    assert_defeq::<ExprTag::Call<FastExpr>, Mode::Fast>();
    assert_defeq::<ExprTag::Call<OneExpr>, Mode::Fast>();
    assert_defeq::<ExprTag::Call<SumExpr>, Mode::Fast>();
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

/// A stateful runtime handler: it overrides `label`, provides its required
/// methods, and inherits the default `describe` and `tagged` bodies.
struct Counter {
    hits: usize,
    id: usize,
}

impl Handler::Interface for Counter {
    const ID: usize = 42;

    fn kind() -> &'static str {
        "counter"
    }

    fn bump(&mut self, by: usize) -> usize {
        self.hits += by;
        self.hits
    }

    fn consume(self) -> usize {
        self.hits
    }

    fn label(&self) -> String {
        format!("counter-{}", self.id)
    }
}

/// A handler witness holding non-trivial runtime state (`Vec<u8>` and
/// `String`), exercising `Data` as an owned buffer.
struct Recorder {
    bytes: std::vec::Vec<u8>,
    name: String,
}

impl Handler::Interface for Recorder {
    const ID: usize = 9;

    fn kind() -> &'static str {
        "recorder"
    }

    fn bump(&mut self, by: usize) -> usize {
        self.bytes.push(by as u8);
        let _ = self.name.len();
        self.bytes.len()
    }

    fn consume(self) -> usize {
        self.bytes.len() + self.name.len()
    }
}

/// A second handler witness that inherits every default method body.
struct Echo;

impl Handler::Interface for Echo {
    const ID: usize = 7;

    fn kind() -> &'static str {
        "echo"
    }

    fn bump(&mut self, _by: usize) -> usize {
        0
    }

    fn consume(self) -> usize {
        0
    }
}

/// A zero-sized carrier for `Config`, to check the zero-overhead claim.
struct ZstConfig;

impl Config::Interface for ZstConfig {
    type Tag = Mode::Safe;
    const MAX_RETRIES: usize = 0;

    fn label() -> &'static str {
        "zst"
    }
}

#[test]
fn stateful_zstruct_runtime_methods() {
    use Handler::AsTrait as _;

    type H = Handler::Data<Counter>;
    let mut h = H::new(Counter { hits: 0, id: 7 });

    assert_eq!(h.describe(), "a handler");
    assert_eq!(h.label(), "counter-7");
    assert_eq!(h.bump(3), 3);
    assert_eq!(h.bump(2), 5);
    assert_eq!(h.hits, 5);
    h.hits += 1;
    assert_eq!(h.as_inner().hits, 6);

    *h.as_inner_mut() = Counter { hits: 10, id: 8 };
    assert_eq!(h.label(), "counter-8");
    assert_eq!(<H as Handler::AsTrait>::kind(), "counter");
    assert_eq!(h.tagged::<u8>(), 0);

    let taken = H::new(Counter { hits: 4, id: 1 });
    assert_eq!(taken.consume(), 4);

    let resettable = H::new(Counter { hits: 1, id: 3 });
    assert_eq!(resettable.reset(2), 3);

    let inner = h.into_inner();
    assert_eq!(inner.hits, 10);

    type R = Handler::Data<Recorder>;
    let mut r = R::new(Recorder {
        bytes: std::vec::Vec::new(),
        name: String::from("rec"),
    });
    assert_eq!(r.bump(4), 1);
    assert_eq!(r.bump(5), 2);
    assert_eq!(r.bytes, vec![4, 5]);
    assert_eq!(r.name, "rec");
    assert_eq!(r.consume(), 5);
}

#[test]
fn zero_sized_zstruct_carrier_is_zero_overhead() {
    type Z = Config::Data<ZstConfig>;
    assert_eq!(core::mem::size_of::<Z>(), 0);
    assert_eq!(core::mem::size_of::<NatPair>(), 0);
    let z = Z::new(ZstConfig);
    assert_eq!(core::mem::size_of_val(&z), 0);
    assert_eq!(<Z as Config::AsTrait>::label(), "zst");
    assert_eq!(<Z as Config::AsTrait>::MAX_RETRIES, 0);
    let _inner: ZstConfig = z.into_inner();
}

#[test]
fn heterogeneous_runtime_erasure() {
    let a: Box<dyn Handler::AsDynTrait> = Box::new(Handler::Data::new(Counter { hits: 0, id: 1 }));
    let b: Box<dyn Handler::AsDynTrait> = Box::new(Handler::Data::new(Echo));

    let mut handlers: std::vec::Vec<Box<dyn Handler::AsDynTrait>> = vec![a, b];
    assert_eq!(handlers[0].describe(), "a handler");
    assert_eq!(handlers[0].label(), "counter-1");
    assert_eq!(handlers[1].label(), "handler-7");
    assert_eq!(handlers[0].bump(2), 2);
    assert_eq!(handlers[0].bump(3), 5);

    let borrowed: &dyn Handler::AsDynTrait = handlers[0].as_ref();
    assert_eq!(borrowed.label(), "counter-1");

    handlers.push(Box::new(Handler::Data::new(Counter { hits: 9, id: 2 })));
    assert_eq!(handlers[2].label(), "counter-2");
}

/// A borrowed record witness storing a `&'a str`.
struct StrRef<'a>(&'a str);

impl<'a> Borrowed::Interface<'a> for StrRef<'a> {
    fn get(&self) -> &'a str {
        self.0
    }
}

#[test]
fn lifetime_parameterized_zstruct() {
    use Borrowed::AsTrait as _;

    let owned = String::from("hello");
    let h = Borrowed::Data::new(StrRef(owned.as_str()));
    assert_eq!(h.get(), "hello");
    assert_eq!(h.get_explicit(), "hello");
    assert_eq!(h.len(), 5);
    assert_eq!(h.label(), "hello");
    assert_eq!(h.as_inner().0, "hello");

    fn takes<'a>(h: &dyn Borrowed::AsDynTrait<'a>) -> &'a str {
        h.get()
    }
    let borrowed: &dyn Borrowed::AsDynTrait<'_> = &h;
    assert_eq!(takes(borrowed), "hello");

    fn boxed<'a>(s: &'a str) -> Box<dyn Borrowed::AsDynTrait<'a> + 'a> {
        Box::new(Borrowed::Data::new(StrRef(s)))
    }
    let b = boxed(owned.as_str());
    assert_eq!(b.get(), "hello");
    assert_eq!(b.len(), 5);
}

#[test]
fn lifetime_parameterized_zenum_and_zfn() {
    type BNilStatic = BorrowedList::BNil<'static>;
    type BOne = BorrowedList::BCons<'static, Nat::Zero, BNilStatic>;
    type BTwo = BorrowedList::BCons<'static, Nat::Succ<Nat::Zero>, BOne>;

    assert_defeq::<BorrowedLen::Call<'static, BNilStatic>, Nat::Zero>();
    assert_defeq::<BorrowedLen::Call<'static, BOne>, Nat::Succ<Nat::Zero>>();
    assert_defeq::<BorrowedLen::Call<'static, BTwo>, Nat::Succ<Nat::Succ<Nat::Zero>>>();

    assert_defeq::<
        BorrowOp::Call<'static, BorrowOp::Lambda<'static, BorrowOpImpl::AsTerm>, BTwo>,
        Nat::Succ<Nat::Succ<Nat::Zero>>,
    >();

    fn assert_borrowed<'a, B: Borrowed::AsTrait<'a>>() {}
    assert_borrowed::<'static, MakeEmptyBorrowed::Call<'static, Unit::Tt>>();

    assert_defeq::<BlockBorrowedLen::Call<'static, BTwo>, Nat::Succ<Nat::Succ<Nat::Zero>>>();
}

/// A borrowed record witness generic in both its lifetime and its type
/// parameter.
struct BorrowedBoxW<'a>(&'a str);

impl<'a> BorrowedBox::Interface<'a, Nat::AsType> for BorrowedBoxW<'a> {
    type Item = Nat::Zero;

    fn borrow(&self) -> &'a str {
        self.0
    }
}

#[test]
fn lifetime_and_type_parameterized_zstruct() {
    use BorrowedBox::AsTrait as _;

    type DStatic = BorrowedBox::Data<'static, Nat::AsType, BorrowedBoxW<'static>>;
    assert_defeq::<BorrowedBox::Item<'static, Nat::AsType, DStatic>, Nat::Zero>();

    let owned = String::from("mixed");
    let d = BorrowedBox::Data::new(BorrowedBoxW(owned.as_str()));
    assert_eq!(d.borrow(), "mixed");
    assert_eq!(d.as_inner().0, "mixed");

    type BorrowedStatic = Borrowed::Data<'static, StrRef<'static>>;
    assert_defeq::<Borrowed::Constant::Call<'static, BorrowedStatic>, Nat::Zero>();
}

#[test]
fn strong_indexed_pi_three_deep_and_can_call_defeq() {
    type Zero = Nat::Zero;
    type One = Nat::Succ<Zero>;
    type Two = Nat::Succ<One>;
    type Four = Nat::lit!(4);
    type Eight = Nat::lit!(8);
    type Vec12 = du_t3_corpus::Vec::VCons<
        Nat::AsType,
        One,
        du_t3_corpus::Vec::VCons<Nat::AsType, Two, du_t3_corpus::Vec::VNil<Nat::AsType>>,
    >;

    /// Strong indexed `decl zfn VecEndo` preserves `N = V::N` through `Call`.
    type Applied = VecEndo::Call<Nat::AsType, VecEndo::Lambda<Nat::AsType, VecId::AsTerm>, Vec12>;
    assert_defeq::<Applied, Vec12>();
    assert_defeq::<<Applied as du_t3_corpus::Vec::HasElim<Nat::AsType>>::N, Two>();
    assert_defeq::<VecId::Call<Vec12>, Vec12>();

    /// Three-deep un-staged call: `CanCall` stays pure with no inner callees.
    fn generic_three_deep<N: Nat::AsTrait>()
    where
        (): ThreeDeep::CanCall<N>,
    {
        fn require_nat<X: Nat::AsTrait>() {}
        require_nat::<ThreeDeep::Call<N>>();
    }
    generic_three_deep::<One>();
    assert_defeq::<ThreeDeep::Call<Zero>, Four>();
    assert_defeq::<ThreeDeep::Call<One>, Eight>();

    /// `CanCall<..., Out = ...>` expresses definitional equality directly.
    fn same_double<A: Nat::AsTrait, B: Nat::AsTrait>()
    where
        (): Double::CanCall<A>,
        (): Double::CanCall<B, Out = Double::Call<A>>,
    {
        assert_defeq::<Double::Call<A>, Double::Call<B>>();
    }
    same_double::<Two, Two>();
}

#[test]
fn dependent_codomain_attachments_multi_sig_and_type_conversion() {
    /// Dependent indexed signature `AppendSig`: `Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    type Appended = AppendSig::Call<
        Nat::AsType,
        AppendSig::Lambda<Nat::AsType, VecAppend::AsTerm>,
        Vec12,
        Vec34,
    >;
    assert_defeq::<Appended, Vec1234>();
    assert_defeq::<<Appended as du_t3_corpus::Vec::HasElim<Nat::AsType>>::N, Four>();

    /// Dependent Pi signature `DepPi<N>: TypeCheck<Fam::Call<N>>`.
    type DepF = DepPi::Lambda<DepFn::AsTerm>;
    assert_defeq::<DepPi::Call<DepF, Zero>, Zero>();
    assert_defeq::<DepPi::Call<DepF, One>, Mode::Safe>();
    fn check_dep_zero<X: TypeCheck<Fam::Call<Zero>>>() {}
    fn check_dep_one<X: TypeCheck<Fam::Call<One>>>() {}
    check_dep_zero::<DepPi::Call<DepF, Zero>>();
    check_dep_one::<DepPi::Call<DepF, One>>();

    /// Call-bearing cell bound signature `HeadDecl`.
    type HeadF = HeadDecl::Lambda<HeadFn::AsTerm>;
    assert_defeq::<HeadDecl::Call<HeadF, Zero, Unit::Tt>, Unit::Tt>();
    assert_defeq::<HeadDecl::Call<HeadF, One, Nat::Zero>, Unit::Tt>();

    /// 3-deep `VecReverse` attached polymorphically to `VecEndo`.
    type Vec21 = du_t3_corpus::Vec::VCons<
        Nat::AsType,
        Two,
        du_t3_corpus::Vec::VCons<Nat::AsType, One, VNilNat>,
    >;
    type Vec4321 = du_t3_corpus::Vec::VCons<
        Nat::AsType,
        Four,
        du_t3_corpus::Vec::VCons<
            Nat::AsType,
            Three,
            du_t3_corpus::Vec::VCons<
                Nat::AsType,
                Two,
                du_t3_corpus::Vec::VCons<Nat::AsType, One, VNilNat>,
            >,
        >,
    >;
    type RevF = VecEndo::Lambda<Nat::AsType, VecReverse::AsTerm>;
    assert_defeq::<VecEndo::Call<Nat::AsType, RevF, Vec12>, Vec21>();
    assert_defeq::<VecEndo::Call<Nat::AsType, RevF, Vec1234>, Vec4321>();
    assert_defeq::<VecEndo::Call<Nat::AsType, RevF, VecEndo::Call<Nat::AsType, RevF, Vec1234>>, Vec1234>();

    /// One standalone `zfn` (`Double`) attached to two unrelated signatures (`NatOp` and `du_t3::std::TFn`).
    fn check_multi_sig_double() {
        assert_defeq::<NatOp::Call<NatOp::Lambda<Double::AsTerm>, Three>, Six>();
        assert_defeq::<
            du_t3::std::TFn::Call<
                Nat::AsType,
                Nat::AsType,
                du_t3::std::TFn::Lambda<Nat::AsType, Nat::AsType, Double::AsTerm>,
                Three,
            >,
            Six,
        >();
    }
    check_multi_sig_double();

    /// Named cross-crate partial-application attachment: `AddOne(N) = Add(1, N)` as `NatOp`.
    fn check_named_partial_app() {
        assert_defeq::<NatOp::Call<NatOp::Lambda<AddOne>, Three>, Four>();
        assert_defeq::<MapNat::Call<NatOp::Lambda<AddOne>, List012>, List123>();
    }
    check_named_partial_app();

    /// Type-level conversion under `Dtt::Eval`: `Vec::AsType<Fam::App<Zero>, Add::App<Two, Two>>`
    /// is definitionally equal to `Vec::AsType<Nat::AsType, Four>`, so `Vec1234` checks at both.
    fn check_converted_vec<V: TypeCheck<du_t3_corpus::Vec::AsType<Fam::App<Zero>, Add::App<Two, Two>>>>() {}
    assert_defeq::<
        du_t3_corpus::Vec::AsType<Fam::App<Zero>, Add::App<Two, Two>>,
        du_t3_corpus::Vec::AsType<Nat::AsType, Four>,
    >();
    check_converted_vec::<Vec1234>();

    /// Every syntactic form carries its exact `Dtt::ExprKind` before evaluation.
    fn check_expr_kinds() {
        assert_defeq::<<Nat::AsType as Dtt::Expr>::Kind, Dtt::ExprKind::Zenum>();
        assert_defeq::<<Nat::Zero as Dtt::Expr>::Kind, Dtt::ExprKind::ZenumCtor>();
        assert_defeq::<<Pair::AsType<Nat::AsType, Nat::AsType> as Dtt::Expr>::Kind, Dtt::ExprKind::Zstruct>();
        assert_defeq::<<NatPair as Dtt::Expr>::Kind, Dtt::ExprKind::ZstructData>();
        assert_defeq::<<NatOp::AsType as Dtt::Expr>::Kind, Dtt::ExprKind::Pi>();
        assert_defeq::<<NatOp::Lambda<Double::AsTerm> as Dtt::Expr>::Kind, Dtt::ExprKind::PiLambda>();
        assert_defeq::<<NatOp::App<NatOp::Lambda<Double::AsTerm>, Two> as Dtt::Expr>::Kind, Dtt::ExprKind::PiApp>();
        assert_defeq::<<Double::AsTerm as Dtt::Expr>::Kind, Dtt::ExprKind::Zfn>();
        assert_defeq::<<AddOne as Dtt::Expr>::Kind, Dtt::ExprKind::Zfn>();
        assert_defeq::<<Add::App<Two, Three> as Dtt::Expr>::Kind, Dtt::ExprKind::ZfnApp>();
        assert_defeq::<<Add::_match_0::MatchAsType as Dtt::Expr>::Kind, Dtt::ExprKind::MatchArm>();
        assert_defeq::<<Dtt::ExprKind::Hole as Dtt::Expr>::Kind, Dtt::ExprKind::ZenumCtor>();
    }
    check_expr_kinds();
}
