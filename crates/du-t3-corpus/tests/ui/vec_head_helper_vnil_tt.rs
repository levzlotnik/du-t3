//! Calling `VecHeadHelper` on `VNil<Nat::AsType>` with `Unit::Tt` fails with
//! `E0271` (`IfSuccOr<Nat::AsType, Zero> == Nat::AsType`, not `Unit::AsType`),
//! proving constructive `noConfusion` is non-vacuous.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3_corpus::*;

pub fn trigger() {
    fn force<T: HasEval>() {}
    force::<VecHeadHelper<Nat::AsType, du_t3_corpus::Vec::VNil<Nat::AsType>, Unit::Tt>>();
}
