//! Calling `VecZip` on two vectors of mismatched length fails with `E0271`.
//! EXPECT_ERROR: E0271

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt_corpus::*;

type VNilNat = dtt_corpus::Vec::VNil<Nat::AsType>;
type Vec1 = dtt_corpus::Vec::VCons<Nat::AsType, Nat::Zero, VNilNat>;
type Vec2 = dtt_corpus::Vec::VCons<Nat::AsType, Nat::Zero, Vec1>;

pub fn trigger() {
    fn force<T>() {}
    force::<VecZip::Call<Nat::AsType, Nat::AsType, Vec2, Vec1>>();
}
