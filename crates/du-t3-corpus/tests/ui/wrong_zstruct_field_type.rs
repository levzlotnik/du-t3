//! Wrong field type in a `zstruct` literal: assigning `Nat::Zero` to
//! `Config::Tag` (which requires `Mode::AsTrait`) fails with `E0277` and
//! `E0271`.
//! EXPECT_ERROR: E0277
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadTagConfig<M: Mode::AsTrait>: Config::AsTrait {
        Config::AsTrait {
            type Tag = Nat::Zero;
            const MAX_RETRIES: usize = 0;
            fn label() -> &'static str { "bad" }
        }
    }
}
