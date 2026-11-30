//! Non-exhaustive `match` inside `zfn as Sig`: omitting `Nil` triggers `E0046`
//! on the `_match_0_check` witness.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Nil`

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn as ListBinOp BadOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> => Cons<T, Head, L2>,
        }
    }
}
