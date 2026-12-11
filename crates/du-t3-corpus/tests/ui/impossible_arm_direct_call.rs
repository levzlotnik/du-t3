//! Calling a match capture directly on an impossible (`=> !`) arm fails with
//! `E0277` because `ArmVNil` implements `Expr`, `InferType`, and `Input` only
//! — never `Eval` or `ArmCheck`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: ArmVNil
//! EXPECT_SUBSTRING: Eval

use du_t3_corpus::*;

pub fn trigger() {
    fn require_eval<T: du_t3::Eval>() {}
    require_eval::<du_t3_corpus::Vec::VHead::_match_0::ArmVNil<Nat::AsType, Nat::Zero>>();
}
