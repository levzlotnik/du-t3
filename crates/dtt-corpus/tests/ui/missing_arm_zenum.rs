//! Non-exhaustive `match` on a `zenum`: omitting `Cons` triggers `E0046` on
//! the `_match_0_check` `Unit`-motive matcher witness.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Cons`

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadListLen<T: Type, L: List::AsTrait<T>>: Nat::AsTrait {
        use List::intro::*;
        match L as List::AsTrait<T> {
            Nil<T> => Nat::Zero,
        }
    }
}
