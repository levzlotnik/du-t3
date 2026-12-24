//! Integration tests for the typed AST evaluator.

du_t3::setup!();
use du_t3::std::{TBool, TNat};
use du_t3_ds_t1_typed_ast_eval::{
    EvalBool, EvalNat, Expr as Ast, eval_bool, eval_nat,
};

type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Five = TNat::lit!(5);
type Seven = TNat::lit!(7);
type Nine = TNat::lit!(9);

type AddExpr = Ast::AddExpr<Ast::Lit<Two>, Ast::Lit<Three>>;
type EqExpr = Ast::EqExpr<Ast::Lit<Two>, Ast::Lit<Three>>;
type NotExpr = Ast::NotExpr<Ast::BLit<TBool::False>>;
type IfNatExpr = Ast::IfNatExpr<
    Ast::EqExpr<Ast::Lit<Two>, Ast::Lit<Two>>,
    Ast::Lit<Seven>,
    Ast::Lit<Nine>,
>;
type IfBoolExpr = Ast::IfBoolExpr<
    Ast::BLit<TBool::True>,
    Ast::BLit<TBool::False>,
    Ast::BLit<TBool::True>,
>;

#[test]
fn type_level_evaluation() {
    assert_defeq::<EvalNat<AddExpr>, Five>();
    assert_defeq::<EvalBool<EqExpr>, TBool::False>();
    assert_defeq::<EvalBool<NotExpr>, TBool::True>();
    assert_defeq::<EvalNat<IfNatExpr>, Seven>();
    assert_defeq::<EvalBool<IfBoolExpr>, TBool::False>();
}

#[test]
fn runtime_evaluation() {
    assert_eq!(eval_nat::<AddExpr>(), 5);
    assert!(!eval_bool::<EqExpr>());
    assert!(eval_bool::<NotExpr>());
    assert_eq!(eval_nat::<IfNatExpr>(), 7);
    assert!(!eval_bool::<IfBoolExpr>());
}