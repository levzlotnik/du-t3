//! Passing end-to-end integration tests for `du-t3-corpus`, compiled as a
//! separate downstream crate to exercise cross-crate visibility, RFC 2451
//! orphan safety (`RevConcat`), definitional equality, runtime `zstruct`
//! items, higher-order application, expression scrutinees, and abstract
//! parametric checks.
//!
//! Uses only the `du-t3` facade (`du_t3::setup!();` + `du_t3::program!`) and
//! carries no crate-level `#![allow(...)]`.

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    /// Cross-crate implementation of `du_t3_corpus::ListBinOp`.
    zfn as ListBinOp RevConcat<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        Concat::Call<T, L2, L1>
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
    type Fst = Double::AsTerm;
    type Snd = Inc::AsTerm;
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
fn assert_defeq<L: AssertEq<R>, R>() {}

/// Abstract parametric identity: `Concat<T, Nil<T>, L> == L`.
fn check_concat_nil_left<T: Type, L: List::AsTrait<T>>()
where
    Concat::Call<T, List::Nil<T>, L>: AssertEq<L>,
{
}

/// Abstract higher-order identity: `ApplyOp<T, Second::AsTerm<T>, L1, L2> == L2`.
fn check_second_abstract<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>()
where
    ApplyOp::Call<T, Second::AsTerm<T>, L1, L2>: AssertEq<L2>,
{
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
    assert_defeq::<ApplyOp::Call<Nat::AsType, Concat::AsTerm<Nat::AsType>, List12, List34>, List1234>();
    assert_defeq::<ApplyOp::Call<Nat::AsType, Second::AsTerm<Nat::AsType>, List12, List34>, List34>();
    assert_defeq::<
        ApplyOp::Call<Nat::AsType, RevConcat::AsTerm<Nat::AsType>, List12, List34>,
        List3412,
    >();
    assert_defeq::<ApplyTwice::Call<Nat::AsType, Concat::AsTerm<Nat::AsType>, List1, List2>, List122>();
    assert_defeq::<MapNat::Call<Double::AsTerm, List012>, List024>();
    assert_defeq::<MapNat::Call<Inc::AsTerm, List012>, List123>();
    assert_defeq::<MapNat::Call<Inc::AsTerm, MapNat::Call<Double::AsTerm, List012>>, List135>();
}

#[test]
fn first_class_function_stored_in_pair() {
    assert_defeq::<NatOp::Apply<Pair::Fst<NatOp::AsType, NatOp::AsType, FnPair>, Two>, Four>();
    assert_defeq::<NatOp::Apply<Pair::Snd<NatOp::AsType, NatOp::AsType, FnPair>, Two>, Three>();
}

#[test]
fn nested_match_inside_zfn_as() {
    assert_defeq::<SmartConcat::Call<Nat::AsType, NilNat, List34>, List34>();
    assert_defeq::<SmartConcat::Call<Nat::AsType, List12, NilNat>, List12>();
    assert_defeq::<SmartConcat::Call<Nat::AsType, List12, List34>, List1234>();
    assert_defeq::<
        ApplyOp::Call<Nat::AsType, SmartConcat::AsTerm<Nat::AsType>, List12, List34>,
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
    fn check_vec_append_nil<T: Type, V2: du_t3_corpus::Vec::AsTrait<T>>()
    where
        VecAppend::Call<T, du_t3_corpus::Vec::VNil<T>, V2>: AssertEq<V2>,
    {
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
    >()
    where
        EqSym::Call<T, du_t3_corpus::Eq::Refl<T, X>>: AssertEq<du_t3_corpus::Eq::Refl<T, X>>,
        EqTrans::Call<T, du_t3_corpus::Eq::Refl<T, X>, P2>: AssertEq<P2>,
    {
    }
    check_eq_parametric::<Nat::AsType, Two, Refl2>();

    fn check_nat_expr<E: Expr::AsTrait<T = Nat::AsType>>() {}
    fn check_mode_expr<E: Expr::AsTrait<T = Mode::AsType>>() {}
    check_nat_expr::<Expr::AddExpr<Expr::LitNat<Two>, Expr::LitNat<Three>>>();
    check_mode_expr::<Expr::LitMode<Mode::Fast>>();

    #[allow(dead_code)]
    fn check_void<T: Type, V: Void::AsTrait>()
    where
        FromVoid::Call<T, V>: TypeCheck<T>,
        Void::Absurd<T, V>: TypeCheck<T>,
    {
    }
}
