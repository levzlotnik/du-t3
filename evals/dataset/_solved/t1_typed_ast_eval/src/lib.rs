//! Indexed GADT expression AST with typed evaluators.
//!
//! `Expr` is indexed by a [`ValTy`] tag, so ill-typed syntax such as adding a
//! boolean literal is rejected by rustc before any runtime code runs.
//!
//! Ill-typed ASTs fail to compile:
//! ```compile_fail
//! use du_t3::std::{TBool, TNat};
//! use du_t3_ds_t1_typed_ast_eval::{Expr, ValTy};
//! type Bad = Expr::AddExpr<Expr::Lit<TNat::lit!(1)>, Expr::BLit<TBool::True>>;
//! fn require_nat<E: Expr::Value<Ty = ValTy::NatTy>>() {}
//! require_nat::<Bad>();
//! ```

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    use zfn TBool::Not as _;
    use zfn TNat::{Add as _, EqNat as _};

    /// The type tags of the expression language.
    zenum ValTy {
        NatTy,
        BoolTy,
    }

    /// A typed expression: natural literals/arithmetic and boolean
    /// literals/comparisons/conditionals.
    zenum Expr: <Ty: ValTy::Value> -> Type {
        Lit<N: TNat::Value> => Expr::Value<Ty = ValTy::NatTy>,
        BLit<B: TBool::Value> => Expr::Value<Ty = ValTy::BoolTy>,
        AddExpr<L: Expr::Value<Ty = ValTy::NatTy>, R: Expr::Value<Ty = ValTy::NatTy>>
            => Expr::Value<Ty = ValTy::NatTy>,
        EqExpr<L: Expr::Value<Ty = ValTy::NatTy>, R: Expr::Value<Ty = ValTy::NatTy>>
            => Expr::Value<Ty = ValTy::BoolTy>,
        NotExpr<B: Expr::Value<Ty = ValTy::BoolTy>> => Expr::Value<Ty = ValTy::BoolTy>,
        IfNatExpr<
            Cond: Expr::Value<Ty = ValTy::BoolTy>,
            Then: Expr::Value<Ty = ValTy::NatTy>,
            Else: Expr::Value<Ty = ValTy::NatTy>,
        > => Expr::Value<Ty = ValTy::NatTy>,
        IfBoolExpr<
            Cond: Expr::Value<Ty = ValTy::BoolTy>,
            Then: Expr::Value<Ty = ValTy::BoolTy>,
            Else: Expr::Value<Ty = ValTy::BoolTy>,
        > => Expr::Value<Ty = ValTy::BoolTy>,
    }

    /// Natural addition helper.
    zfn NatAdd<A: TNat::Value, B: TNat::Value>: TNat::Value {
        TNat::Add<A, B>
    }

    /// Natural equality helper.
    zfn NatEq<A: TNat::Value, B: TNat::Value>: TBool::Value {
        TNat::EqNat<A, B>
    }

    /// Boolean negation helper.
    zfn BoolNot<B: TBool::Value>: TBool::Value {
        TBool::Not<B>
    }

    /// Boolean conditional on naturals.
    zfn IfNat<C: TBool::Value, T: TNat::Value, E: TNat::Value>: TNat::Value {
        use TBool::intro::*;
        match C {
            True => T,
            False => E,
        }
    }

    /// Boolean conditional on booleans.
    zfn IfBool<C: TBool::Value, T: TBool::Value, E: TBool::Value>: TBool::Value {
        use TBool::intro::*;
        match C {
            True => T,
            False => E,
        }
    }

    /// Evaluate a natural-typed expression.
    zfn EvalNat<E: Expr::Value<Ty = ValTy::NatTy>>: TNat::Value {
        use Expr::intro::*;
        match E as Expr::Value<Ty: ValTy::Value = ValTy::NatTy> {
            Lit<N: TNat::Value> => N,
            BLit<B: TBool::Value> => !,
            AddExpr<L: Expr::Value<Ty = ValTy::NatTy>, R: Expr::Value<Ty = ValTy::NatTy>> =>
                NatAdd<EvalNat<L>, EvalNat<R>>,
            EqExpr<L: Expr::Value<Ty = ValTy::NatTy>, R: Expr::Value<Ty = ValTy::NatTy>> => !,
            NotExpr<B: Expr::Value<Ty = ValTy::BoolTy>> => !,
            IfNatExpr<
                Cond: Expr::Value<Ty = ValTy::BoolTy>,
                Then: Expr::Value<Ty = ValTy::NatTy>,
                Else: Expr::Value<Ty = ValTy::NatTy>,
            > => IfNat<EvalBool<Cond>, EvalNat<Then>, EvalNat<Else>>,
            IfBoolExpr<
                Cond: Expr::Value<Ty = ValTy::BoolTy>,
                Then: Expr::Value<Ty = ValTy::BoolTy>,
                Else: Expr::Value<Ty = ValTy::BoolTy>,
            > => !,
        }
    }

    /// Evaluate a boolean-typed expression.
    zfn EvalBool<E: Expr::Value<Ty = ValTy::BoolTy>>: TBool::Value {
        use Expr::intro::*;
        match E as Expr::Value<Ty: ValTy::Value = ValTy::BoolTy> {
            Lit<N: TNat::Value> => !,
            BLit<B: TBool::Value> => B,
            AddExpr<L: Expr::Value<Ty = ValTy::NatTy>, R: Expr::Value<Ty = ValTy::NatTy>> => !,
            EqExpr<L: Expr::Value<Ty = ValTy::NatTy>, R: Expr::Value<Ty = ValTy::NatTy>> =>
                NatEq<EvalNat<L>, EvalNat<R>>,
            NotExpr<B: Expr::Value<Ty = ValTy::BoolTy>> =>
                BoolNot<EvalBool<B>>,
            IfNatExpr<
                Cond: Expr::Value<Ty = ValTy::BoolTy>,
                Then: Expr::Value<Ty = ValTy::NatTy>,
                Else: Expr::Value<Ty = ValTy::NatTy>,
            > => !,
            IfBoolExpr<
                Cond: Expr::Value<Ty = ValTy::BoolTy>,
                Then: Expr::Value<Ty = ValTy::BoolTy>,
                Else: Expr::Value<Ty = ValTy::BoolTy>,
            > => IfBool<EvalBool<Cond>, EvalBool<Then>, EvalBool<Else>>,
        }
    }

    /// Evaluate a natural-typed expression to a runtime `usize`.
    pub fn eval_nat<E: Expr::Value<Ty = ValTy::NatTy>>() -> usize
    where
        EvalNat<E>: TNat::Value,
        Eval<EvalNat<E>>: TNat::Reify,
    {
        TNat::to_usize::<EvalNat<E>>()
    }

    /// Evaluate a boolean-typed expression to a runtime `bool`.
    pub fn eval_bool<E: Expr::Value<Ty = ValTy::BoolTy>>() -> bool
    where
        EvalBool<E>: TBool::Value,
        Eval<EvalBool<E>>: TBool::Reify,
    {
        TBool::to_bool::<EvalBool<E>>()
    }
}