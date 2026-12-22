//! Strong indexed Pi signatures, dependent codomain attachments, multi-sig
//! attachments, local partial-application `zfn`s, type conversion, and
//! relational `Dtt::ExprKind` verification under the MLTT + NbE ABI.

du_t3::setup!();
use du_t3::std::TFn;
use du_t3_corpus::*;
use crate::common::*;

du_t3::program! {
    use decl zfn TFn;
    use zfn du_t3_corpus::{Add, DepFn, Double, Fam, VecAppend, VecId, VecReverse};

    /// Unary natural operator Pi signature.
    decl zfn NatOp {} <N: Nat::Value> -> Nat::Value;

    /// Strong indexed vector endofunction Pi signature preserving length `V::N`.
    decl zfn VecEndo { T: Type } <V: du_t3_corpus::Vec::Value<T>>
        -> du_t3_corpus::Vec::Value<T, N = V::N>;

    /// Dependent indexed Pi signature: `Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    decl zfn AppendSig { T: Type } <
        V1: du_t3_corpus::Vec::Value<T>,
        V2: du_t3_corpus::Vec::Value<T>,
    > -> du_t3_corpus::Vec::Value<T, N = Add<V1::N, V2::N>>;

    /// Dependent Pi signature with large-eliminated codomain `Fam<N>`.
    decl zfn DepPi {} <N: Nat::Value> -> OfType<Fam<N>>;

    /// Map a `NatOp` across a `List<Nat>`.
    zfn MapNat<F: NatOp::Value, L: List::Value<Nat::AsType>>: List::Value<Nat::AsType> {
        use List::intro::*;
        match L as List::Value<Nat::AsType> {
            Nil<Nat::AsType> => Nil<Nat::AsType>,
            Cons<Nat::AsType, Head: Nat::Value, Tail: List::Value<Nat::AsType>> =>
                Cons<Nat::AsType, NatOp::App<F, Head>, MapNat<F, Tail>>,
        }
    }

    /// Local wrapper around `Double` attached to both `NatOp` and `du_t3::std::TFn`.
    zfn LocalDouble<N: Nat::Value>: Nat::Value {
        Double<N>
    }

    /// Local partial-application `zfn` (`AddOne(N) = 1 + N`).
    zfn AddOne<N: Nat::Value>: Nat::Value {
        Add<Nat::Succ<Nat::Zero>, N>
    }

    /// Direct attachments of local and cross-crate `zfn`s to `NatOp`,
    /// `du_t3::std::TFn`, `VecEndo`, `AppendSig`, and `DepPi`.
    impl zfn NatOp {} for LocalDouble<N>;
    impl zfn TFn { A = Nat::AsType, B = Nat::AsType } for LocalDouble<N>;
    impl zfn NatOp {} for AddOne<N>;
    impl zfn VecEndo { T = Nat::AsType } for VecId<V>;
    impl<T: Type> zfn VecEndo { T = T } <V> for VecReverse<T, V>;
    impl<T: Type> zfn AppendSig { T = T } <V1, V2> for VecAppend<T, V1, V2>;
    impl zfn DepPi {} for DepFn<N>;
}

#[test]
fn strong_indexed_pi_three_deep_and_can_call_defeq() {
    type FourNat = Nat::lit!(4);
    type EightNat = Nat::lit!(8);

    /// Strong indexed `decl zfn VecEndo` preserves `N = V::N` through `App`.
    type Applied = VecEndo::App<Nat::AsType, VecEndo::Lambda<Nat::AsType, VecId__Lambda>, Vec12>;
    assert_defeq::<Applied, Vec12>();
    assert_defeq::<<Applied as du_t3_corpus::Vec::Intro<Nat::AsType>>::N, Two>();
    assert_defeq::<VecId<Vec12>, Vec12>();

    /// Three-deep un-staged call under `Dtt::Evaluator: ThreeDeep__CanCall<Eval<N>>`.
    fn generic_three_deep<N: Nat::Value>()
    where
        Dtt::Evaluator: ThreeDeep__CanCall<Eval<N>>,
    {
        fn require_nat<X: Nat::Value>() {}
        require_nat::<ThreeDeep<N>>();
    }
    generic_three_deep::<One>();
    assert_defeq::<ThreeDeep<Zero>, FourNat>();
    assert_defeq::<ThreeDeep<One>, EightNat>();

    /// Direct `IsDefEq` over `Double<A>` and `Double<B>`.
    fn same_double<A: Nat::Value, B: Nat::Value>()
    where
        Dtt::Evaluator: Double__CanCall<Eval<A>> + Double__CanCall<Eval<B>>,
        Double<B>: IsDefEq<Double<A>>,
    {
        assert_defeq::<Double<A>, Double<B>>();
    }
    same_double::<Two, Two>();
}

#[test]
fn dependent_codomain_attachments_multi_sig_and_type_conversion() {
    /// Dependent indexed signature `AppendSig`: `Vec<T, n> -> Vec<T, m> -> Vec<T, n + m>`.
    type Appended = AppendSig::App<
        Nat::AsType,
        AppendSig::Lambda<Nat::AsType, VecAppend__Lambda>,
        Vec12,
        Vec34,
    >;
    assert_defeq::<Appended, Vec1234>();
    assert_defeq::<<Appended as du_t3_corpus::Vec::Intro<Nat::AsType>>::N, Four>();

    /// Dependent Pi signature `DepPi<N>: OfType<Fam<N>>`.
    type DepF = DepPi::Lambda<DepFn__Lambda>;
    assert_defeq::<DepPi::App<DepF, Zero>, Zero>();
    assert_defeq::<DepPi::App<DepF, One>, Mode::Safe>();
    fn check_dep_zero<X: OfType<Fam<Zero>>>() {}
    fn check_dep_one<X: OfType<Fam<One>>>() {}
    check_dep_zero::<DepPi::App<DepF, Zero>>();
    check_dep_one::<DepPi::App<DepF, One>>();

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
    type RevF = VecEndo::Lambda<Nat::AsType, VecReverse__Lambda>;
    assert_defeq::<VecEndo::App<Nat::AsType, RevF, Vec12>, Vec21>();
    assert_defeq::<VecEndo::App<Nat::AsType, RevF, Vec1234>, Vec4321>();
    assert_defeq::<
        VecEndo::App<Nat::AsType, RevF, VecEndo::App<Nat::AsType, RevF, Vec1234>>,
        Vec1234,
    >();

    /// One local `zfn` (`LocalDouble`) attached to two unrelated signatures (`NatOp` and `TFn`).
    fn check_multi_sig_double() {
        assert_defeq::<NatOp::App<NatOp::Lambda<LocalDouble__Lambda>, Three>, Six>();
        assert_defeq::<
            TFn::App<
                Nat::AsType,
                Nat::AsType,
                TFn::Lambda<Nat::AsType, Nat::AsType, LocalDouble__Lambda>,
                Three,
            >,
            Six,
        >();
    }
    check_multi_sig_double();

    /// Local partial-application `zfn` attachment: `AddOne(N) = Add(1, N)` as `NatOp`.
    type List123 = List::Cons<
        Nat::AsType,
        One,
        List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Three, NilNat>>,
    >;
    assert_defeq::<NatOp::App<NatOp::Lambda<AddOne__Lambda>, Three>, Four>();
    assert_defeq::<MapNat<NatOp::Lambda<AddOne__Lambda>, List012>, List123>();

    /// Type-level conversion under `HasEval`: `Vec::AsType<Fam<Zero>, Add<Two, Two>>`
    /// is definitionally equal to `Vec::AsType<Nat::AsType, Four>`, so `Vec1234` checks at both.
    fn check_converted_vec<V: OfType<du_t3_corpus::Vec::AsType<Fam<Zero>, Add<Two, Two>>>>() {}
    assert_defeq::<
        du_t3_corpus::Vec::AsType<Fam<Zero>, Add<Two, Two>>,
        du_t3_corpus::Vec::AsType<Nat::AsType, Four>,
    >();
    check_converted_vec::<Vec1234>();

    /// Every syntactic form carries its exact relational `Dtt::ExprKind` before evaluation.
    fn check_expr_kinds() {
        assert_defeq::<<Nat::AsType as Dtt::Expr>::__DttExprKind, Dtt::ExprKind::Zenum>();
        assert_defeq::<<Nat::Zero as Dtt::Expr>::__DttExprKind, Dtt::ExprKind::ZenumCtor<Nat::AsType>>();
        assert_defeq::<
            <Pair::AsType<Nat::AsType, Nat::AsType> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::Zstruct,
        >();
        assert_defeq::<
            <NatPair as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::ZstructData<Pair::AsType<Nat::AsType, Nat::AsType>>,
        >();
        assert_defeq::<<NatOp::AsType as Dtt::Expr>::__DttExprKind, Dtt::ExprKind::Pi>();
        assert_defeq::<
            <NatOp::Lambda<LocalDouble__Lambda> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::PiLambda<NatOp::AsType>,
        >();
        assert_defeq::<<Double__Lambda as Dtt::Expr>::__DttExprKind, Dtt::ExprKind::Zfn>();
        assert_defeq::<
            <Add<Two, Three> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::ZfnApp<Add__Lambda>,
        >();
        assert_defeq::<
            <NatOp::App<NatOp::Lambda<LocalDouble__Lambda>, Two> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::PiApp<NatOp::AsType>,
        >();
        assert_defeq::<
            <Dtt::ExprKind::Hole<Add__Lambda, Add<Two, Three>> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::ZenumCtor<Dtt::ExprKind::AsType>,
        >();
    }
    check_expr_kinds();
}
