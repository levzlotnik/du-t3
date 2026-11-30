//! Calling `VecHeadHelper` on `VNil<Nat::AsType>` with `Unit::Tt` fails with
//! `E0271` (`IfSuccOr<Nat::AsType, Zero> == Nat::AsType`, not `Unit::AsType`),
//! proving constructive `noConfusion` is non-vacuous.
//! EXPECT_ERROR: E0271

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;

pub fn trigger() {
    fn force<T>() {}
    force::<VecHeadHelper::Call<Nat::AsType, dtt_corpus::Vec::VNil<Nat::AsType>, Unit::Tt>>();
}
