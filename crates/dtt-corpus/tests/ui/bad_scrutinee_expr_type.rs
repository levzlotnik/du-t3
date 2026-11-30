//! Bad scrutinee type on an expression scrutinee: matching on
//! `Double::Call<N>` (which has type `Nat::AsTrait`) as `Mode::AsTrait`.
//! Under plain `rustc`, recursive `Double` triggers `E0275` overflow
//! preemption; `dtt-driver` Phase 2B preempts this cleanly with a `[dtt]`
//! scrutinee type-mismatch error before `analysis` runs.
//! EXPECT_ERROR: E0275

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadExprScrut<N: Nat::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        match Double::Call<N> as Mode::AsTrait {
            Fast => Fast,
            Safe => Safe,
        }
    }
}
