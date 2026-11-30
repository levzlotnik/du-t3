//! Bad `let` bound inside a `ComputeBlock` whose RHS is a recursive callee
//! (`Double::Call<N>`): under `Body: Eval<AllArgs...>`, rustc reports the exact
//! `E0271` + `E0277` mismatch directly without `E0275` overflow.
//! EXPECT_ERROR: E0271
//! EXPECT_ERROR: E0277
//! EXPECT_CONTAINS: Mode::AsType

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadLetRecursive<N: Nat::AsTrait>: Nat::AsTrait {
        {
            let S: Mode::AsTrait = Double::Call<N>;
            N
        }
    }
}
