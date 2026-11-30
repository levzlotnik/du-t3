//! Non-exhaustive `match` on an expression scrutinee: omitting `Succ` in
//! `match Double::Call<N> as Nat::AsTrait` fails with `E0046` on the
//! `_match_1_check` `Unit`-motive witness.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Succ`

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn MissingExprScrutArm<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        match Double::Call<N> as Nat::AsTrait {
            Zero => Mode::Fast,
        }
    }
}
