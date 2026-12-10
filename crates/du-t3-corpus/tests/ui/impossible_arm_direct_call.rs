//! Calling a match capture directly on an impossible (`=> !`) arm fails with
//! `E0277` because `ArmVNil` implements `InferType` and `Input` only — never
//! `ImplCompute` or `Domain`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: ArmVNil
//! EXPECT_SUBSTRING: Domain

use du_t3_corpus::*;

pub fn trigger() {
    fn force<T>() {}
    force::<
        du_t3_corpus::Vec::VHead::_match_0::Call<
            Nat::AsType,
            Nat::Zero,
            du_t3_corpus::Vec::VNil<Nat::AsType>,
        >,
    >();
}
