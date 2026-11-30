//! Missing item in a `zstruct` literal: omitting `MAX_RETRIES` fails with
//! `E0046` on the emitted `_struct_0::Carrier` interface impl.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `MAX_RETRIES`

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn IncompleteConfig<M: Mode::AsTrait>: Config::AsTrait {
        Config::AsTrait {
            type Tag = M;
            fn label() -> &'static str { "broken" }
        }
    }
}
