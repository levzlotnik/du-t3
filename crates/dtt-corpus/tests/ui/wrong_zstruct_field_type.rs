//! Wrong field type in a `zstruct` literal: assigning `Nat::Zero` to
//! `Config::Tag` (which requires `Mode::AsTrait`) fails with `E0277` and
//! `E0271`.
//! EXPECT_ERROR: E0277
//! EXPECT_ERROR: E0271

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadTagConfig<M: Mode::AsTrait>: Config::AsTrait {
        Config::AsTrait {
            type Tag = Nat::Zero;
            const MAX_RETRIES: usize = 0;
            fn label() -> &'static str { "bad" }
        }
    }
}
