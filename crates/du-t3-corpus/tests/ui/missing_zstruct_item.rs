//! Missing item in a `zstruct` literal: omitting `MAX_RETRIES` fails with
//! `E0046` on the emitted `_struct_0::Carrier` interface impl.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `MAX_RETRIES`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn IncompleteConfig<M: Mode::AsTrait>: Config::AsTrait {
        Config::AsTrait {
            type Tag = M;
            fn label() -> &'static str { "broken" }
        }
    }
}
