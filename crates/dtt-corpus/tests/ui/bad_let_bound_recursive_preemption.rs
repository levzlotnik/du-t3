//! Bad `let` bound inside a `ComputeBlock` whose RHS is a recursive callee
//! (`Double::Call<N>`): rustc's solver hits `E0275` overflow preemption before
//! rendering the underlying `E0277` mismatch.
//! EXPECT_ERROR: E0275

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
