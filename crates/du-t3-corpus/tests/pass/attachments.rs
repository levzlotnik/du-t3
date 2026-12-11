//! Strong indexed Pi signatures, dependent codomain attachments, multi-sig
//! attachments, call-bearing `TypeCell = Expr` attachments, type conversion,
//! and relational `Dtt::ExprKind` verification.

du_t3::setup!();
use du_t3_corpus::*;
use crate::common::*;

#[test]
fn strong_indexed_pi_three_deep_and_can_call_defeq() {
    type Four = Nat::lit!(4);
    type Eight = Nat::lit!(8);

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
    assert_defeq::<
        VecEndo::Call<Nat::AsType, RevF, VecEndo::Call<Nat::AsType, RevF, Vec1234>>,
        Vec1234,
    >();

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

    /// H1: call-bearing `TypeCell = Expr` attachments (both polymorphic and concrete).
    fn check_call_bearing_type_cell_attachments() {
        type Tag0 = TaggedOp::Lambda<
            du_t3_corpus::Vec::AsType<Nat::AsType, Zero>,
            Fam::Call<Zero>,
            TaggedId::AsTerm,
        >;
        assert_defeq::<
            TaggedOp::Call<
                du_t3_corpus::Vec::AsType<Nat::AsType, Zero>,
                Fam::Call<Zero>,
                Tag0,
                Two,
            >,
            Two,
        >();
        type Tag1 = TaggedOp::Lambda<
            du_t3_corpus::Vec::AsType<Nat::AsType, One>,
            Fam::Call<One>,
            TaggedId::AsTerm,
        >;
        assert_defeq::<
            TaggedOp::Call<
                du_t3_corpus::Vec::AsType<Nat::AsType, One>,
                Fam::Call<One>,
                Tag1,
                Mode::Safe,
            >,
            Mode::Safe,
        >();
        assert_defeq::<
            ListBinOp::Call<
                Fam::Call<Zero>,
                ListBinOp::Lambda<Fam::Call<Zero>, FamConcat>,
                List12,
                List34,
            >,
            List1234,
        >();
    }
    check_call_bearing_type_cell_attachments();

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
            <NatOp::Lambda<Double::AsTerm> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::PiLambda<NatOp::AsType>,
        >();
        assert_defeq::<<Double::AsTerm as Dtt::Expr>::__DttExprKind, Dtt::ExprKind::Zfn>();
        assert_defeq::<<AddOne as Dtt::Expr>::__DttExprKind, Dtt::ExprKind::Zfn>();
        assert_defeq::<
            <Add::App<Two, Three> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::ZfnApp<Add::AsTerm>,
        >();
        assert_defeq::<
            <NatOp::App<NatOp::Lambda<Double::AsTerm>, Two> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::PiApp<NatOp::AsType>,
        >();
        assert_defeq::<
            <<Double::AsTerm as NatOp::Interface>::Apply<Two> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::PiAdapter<NatOp::AsType, Double::AsTerm>,
        >();
        assert_defeq::<
            <Add::_match_0::Motive<Three> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::Motive<Nat::AsType>,
        >();
        assert_defeq::<
            <Add::_match_0::Matcher<Three> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::Matcher<Nat::AsType, Add::_match_0::Motive<Three>>,
        >();
        assert_defeq::<
            <Add::_match_0::ArmZero<Three> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::MatchArm<
                Nat::AsType,
                Add::_match_0::Motive<Three>,
                Add::_match_0::Matcher<Three>,
            >,
        >();
        assert_defeq::<
            <MakeConfig::_match_0::_struct_0::Carrier as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::StructCarrier<Config::AsType>,
        >();
        assert_defeq::<
            <AddThenDouble::_block_0::LocalCapture<Two, Three> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::Block<AddThenDouble::AsTerm>,
        >();
        assert_defeq::<
            <Add::_match_0::MatchAsType as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::InternalType,
        >();
        assert_defeq::<
            <NatOp::ApplyAsType as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::InternalType,
        >();
        assert_defeq::<
            <Dtt::ExprKind::Hole<Add::AsTerm, Add::App<Two, Three>> as Dtt::Expr>::__DttExprKind,
            Dtt::ExprKind::ZenumCtor<Dtt::ExprKind::AsType>,
        >();
    }
    check_expr_kinds();
}
