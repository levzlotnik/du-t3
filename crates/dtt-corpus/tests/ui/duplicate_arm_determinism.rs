//! Determinism violation: duplicate `Zero` arms produce conflicting `Eval`
//! impls rejected by coherence (`E0119`).
//! EXPECT_ERROR: E0119

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn Overlap<N: Nat::AsTrait>: Nat::AsTrait {
        use Nat::intro::*;
        match N as Nat::AsTrait {
            Zero => Zero,
            Zero => Succ<Zero>,
            Succ<K: Nat::AsTrait> => K,
        }
    }
}
