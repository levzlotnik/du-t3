//! Calling a match capture directly on an impossible (`=> !`) arm fails with
//! `E0277` because `ArmVNil` implements `Expr`, `InferType`, and `Input` only
//! — never `NormalForm` or `ArmCheck`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: ArmVNil
//! EXPECT_SUBSTRING: NormalForm

use du_t3_corpus::*;

pub fn trigger() {
    fn require_eval<T: du_t3::NormalForm>() {}
    require_eval::<
        du_t3_corpus::Vec::__du_t3_compute_VHead::_match_0::ArmVNil<Nat::AsType, Nat::Zero>,
    >();
}
