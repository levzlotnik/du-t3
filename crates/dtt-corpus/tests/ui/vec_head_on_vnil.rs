//! Calling `VecHead` on `VNil` fails with `E0271` because `VNil`'s `N` index
//! is `Nat::Zero`, not `Nat::Succ<Zero>`.
//! EXPECT_ERROR: E0271
//! EXPECT_CONTAINS: Zero

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt_corpus::*;

pub fn trigger() {
    fn force<T>() {}
    force::<VecHead::Call<Nat::AsType, Nat::Zero, dtt_corpus::Vec::VNil<Nat::AsType>>>();
}
