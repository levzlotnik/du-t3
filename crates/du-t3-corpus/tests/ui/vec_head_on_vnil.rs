//! Calling `VecHead` on `VNil` fails with `E0271` because `VNil`'s `N` index
//! is `Nat::Zero`, not `Nat::Succ<Zero>`.
//! EXPECT_ERROR: E0271
//! EXPECT_SUBSTRING: Zero

du_t3::setup!();
use du_t3_corpus::*;

pub fn trigger() {
    fn force<T: HasEval>() {}
    force::<VecHead<Nat::AsType, Nat::Zero, du_t3_corpus::Vec::VNil<Nat::AsType>>>();
}
