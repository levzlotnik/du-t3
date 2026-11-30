//! Bad `let` bound inside a `ComputeBlock` with a direct (non-recursive) RHS
//! fails with `E0277`.
//! EXPECT_ERROR: E0277

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadLetDirect<N: Nat::AsTrait>: Nat::AsTrait {
        {
            let S: Mode::AsTrait = Nat::Zero;
            N
        }
    }
}
