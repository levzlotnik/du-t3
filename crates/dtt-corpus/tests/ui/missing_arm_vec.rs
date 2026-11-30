//! Non-exhaustive match on indexed `zenum Vec`: omitting `VNil` fails with
//! `E0046` on `_match_0_check`.
//! EXPECT_ERROR: E0046
//! EXPECT_CONTAINS: missing: `VNil`

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadVec<T: Type, V: dtt_corpus::Vec::AsTrait<T>>: Nat::AsTrait {
        use dtt_corpus::Vec::intro::*;
        match V as dtt_corpus::Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VCons<T, Head: TypeCheck<T>, Tail: dtt_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
