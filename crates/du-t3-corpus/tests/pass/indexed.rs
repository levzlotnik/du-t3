//! ATB-indexed GADTs (`Vec`, `Fin`, `Eq`, `Expr`, `TagBox`, `OfType`) and
//! `Void` elimination.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

#[test]
fn indexed_vec_operations_and_noconfusion() {
    assert_defeq::<VecDoubleAll<Vec012>, Vec024>();
    assert_defeq::<VecSum<Vec12>, Three>();
    assert_defeq::<VecAppend<Nat::AsType, Vec12, Vec34>, Vec1234>();
    assert_defeq::<DoubleVecAppend<Nat::AsType, Vec1, Vec2, Vec34>, Vec1234>();

    /// Parametric identity: `VecAppend<T, VNil<T>, V2> == V2`.
    fn check_vec_append_nil<T: Type, V2: du_t3_corpus::Vec::Value<T>>() {
        assert_defeq::<VecAppend<T, du_t3_corpus::Vec::VNil<T>, V2>, V2>();
    }
    check_vec_append_nil::<Nat::AsType, Vec34>();

    assert_defeq::<VecHead<Nat::AsType, One, Vec12>, One>();
    assert_defeq::<VecTail<Nat::AsType, One, Vec12>, Vec2>();

    type Zipped = VecZip<Nat::AsType, Nat::AsType, Vec12, Vec34>;
    type ZHead = VecHead<Pair::AsType<Nat::AsType, Nat::AsType>, One, Zipped>;
    type ZTail = VecTail<Pair::AsType<Nat::AsType, Nat::AsType>, One, Zipped>;
    type ZTailHead = VecHead<Pair::AsType<Nat::AsType, Nat::AsType>, Zero, ZTail>;
    assert_defeq::<Pair::Fst<Nat::AsType, Nat::AsType, ZHead>, One>();
    assert_defeq::<Pair::Snd<Nat::AsType, Nat::AsType, ZHead>, Three>();
    assert_defeq::<Pair::Fst<Nat::AsType, Nat::AsType, ZTailHead>, Two>();
    assert_defeq::<Pair::Snd<Nat::AsType, Nat::AsType, ZTailHead>, Four>();

    type ListOfVec2 = List::Cons<
        du_t3_corpus::Vec::AsType<Nat::AsType, Two>,
        Vec12,
        List::Nil<du_t3_corpus::Vec::AsType<Nat::AsType, Two>>,
    >;
    fn check_vec_list<L: List::Value<du_t3_corpus::Vec::AsType<Nat::AsType, Two>>>() {}
    check_vec_list::<ListOfVec2>();

    assert_defeq::<VecSnoc<Nat::AsType, Vec12, Three>, du_t3_corpus::Vec::VCons<Nat::AsType, One, du_t3_corpus::Vec::VCons<Nat::AsType, Two, du_t3_corpus::Vec::VCons<Nat::AsType, Three, VNilNat>>>>();
    assert_defeq::<VecReverse<Nat::AsType, Vec12>, du_t3_corpus::Vec::VCons<Nat::AsType, Two, Vec1>>();
    assert_defeq::<VecId<Vec12>, Vec12>();
    assert_defeq::<VecTailHelper<Nat::AsType, Vec12>, Vec2>();
}

#[test]
fn indexed_fin_eq_expr_and_void() {
    fn check_fin2<I: Fin::Value<N = Two>>() {}
    check_fin2::<Fin::FZero<One>>();
    check_fin2::<Fin::FSucc<Fin::FZero<Zero>>>();

    type Refl2 = du_t3_corpus::Eq::Refl<Nat::AsType, Two>;
    assert_defeq::<EqSym<Nat::AsType, Refl2>, Refl2>();
    assert_defeq::<EqTrans<Nat::AsType, Refl2, Refl2>, Refl2>();

    fn check_eq_parametric<
        T: Type,
        X: OfType<T>,
        P2: du_t3_corpus::Eq::Value<T, __NF: du_t3_corpus::Eq::Canonical<T, A: IsDefEq<X>>>,
    >() {
        assert_defeq::<EqSym<T, du_t3_corpus::Eq::Refl<T, X>>, du_t3_corpus::Eq::Refl<T, X>>();
        assert_defeq::<EqTrans<T, du_t3_corpus::Eq::Refl<T, X>, P2>, P2>();
    }
    check_eq_parametric::<Nat::AsType, Two, Refl2>();

    fn check_nat_expr<E: du_t3_corpus::Expr::Value<T = Nat::AsType>>() {}
    fn check_mode_expr<E: du_t3_corpus::Expr::Value<T = Mode::AsType>>() {}
    check_nat_expr::<
        du_t3_corpus::Expr::AddExpr<
            du_t3_corpus::Expr::LitNat<Two>,
            du_t3_corpus::Expr::LitNat<Three>,
        >,
    >();
    check_mode_expr::<du_t3_corpus::Expr::LitMode<Mode::Fast>>();

    trait VoidTooth {
        type FromVoidChecked<T: Type, V: Void::Value>: OfType<T>;
        type AbsurdChecked<T: Type, V: Void::Value>: OfType<T>;
    }
    impl VoidTooth for () {
        type FromVoidChecked<T: Type, V: Void::Value> = FromVoid<T, V>;
        type AbsurdChecked<T: Type, V: Void::Value> = Void::Absurd<T, V>;
    }
    fn require<W: VoidTooth>() {}
    require::<()>();
}

#[test]
fn indexed_zenum_with_unbounded_index() {
    type Boxed = TagBox::Tagged<Nat::AsType, Mode::AsType>;
    assert_defeq::<TagBoxId<Nat::AsType, Boxed>, Boxed>();

    /// The unbounded `Tag` index is inhabited by an arbitrary type-level value.
    fn check_box<B: TagBox::Value<Nat::AsType, Tag = Mode::AsType>>() {}
    check_box::<Boxed>();

    assert_defeq::<TagBoxId<Nat::AsType, TagBoxId<Nat::AsType, Boxed>>, Boxed>();
}

#[test]
fn atb_bound_type_index_narrowing() {
    /// The arm field `X: Nat::Value` narrows against the ATB-bound
    /// `T = Nat::AsType`, so the witness restates `OfType<Nat::AsType>`.
    type OfZero = TypedBox::Of<Nat::Zero>;
    assert_defeq::<TypedBoxTag<OfZero>, Bool::Tt>();
}

#[test]
fn matches_on_gadts_with_value_bounded_fields() {
    /// A match on `Fin`, whose `FZero` field is bounded by another domain's
    /// `Value`, counts the `FSucc` layers of a bounded index.
    type ThirdOfFive = Fin::lit!(2 below 5);
    type FirstOfOne = Fin::lit!(0 below 1);
    assert_defeq::<FinDepth<ThirdOfFive>, Two>();
    assert_defeq::<FinDepth<FirstOfOne>, Zero>();
    assert_defeq::<FinDepth<Fin::FSucc<Fin::FSucc<Fin::FSucc<Fin::FZero<Zero>>>>>, Three>();

    /// A match on the index-`Type` GADT `Expr` reads fields bounded by
    /// `Nat::Value` and `Mode::Value`, and recurses at a concrete index.
    type SafeExpr = du_t3_corpus::Expr::LitMode<Mode::Safe>;
    type FastExpr = du_t3_corpus::Expr::LitMode<Mode::Fast>;
    type OneExpr = du_t3_corpus::Expr::LitNat<One>;
    type SumExpr = du_t3_corpus::Expr::AddExpr<
        du_t3_corpus::Expr::LitNat<One>,
        du_t3_corpus::Expr::LitNat<Two>,
    >;
    assert_defeq::<ExprTag<SafeExpr>, Mode::Safe>();
    assert_defeq::<ExprTag<FastExpr>, Mode::Fast>();
    assert_defeq::<ExprTag<OneExpr>, Mode::Fast>();
    assert_defeq::<ExprTag<SumExpr>, Mode::Fast>();
}
