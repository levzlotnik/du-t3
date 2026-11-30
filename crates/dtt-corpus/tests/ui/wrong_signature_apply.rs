//! Signature mismatch on higher-order application: passing `Inc::AsTerm`
//! (`NatOp`) where `ListBinOp::AsTrait<Nat::AsType>` is required fails with
//! `E0277`.
//! EXPECT_ERROR: E0277

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;

type NilNat = List::Nil<Nat::AsType>;

fn assert_defeq<L: AssertEq<R>, R>() {}

pub fn bad_apply() {
    assert_defeq::<ApplyOp::Call<Nat::AsType, Inc::AsTerm, NilNat, NilNat>, NilNat>();
}
