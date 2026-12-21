//! Wrong field type in a `zstruct` literal: assigning `Nat::Zero` to
//! `Config::Tag` (which requires `Mode::Value`) fails with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadTagConfig<M: Mode::Value>: Config::Value {
        Config::Value {
            type Tag = Nat::Zero;
            const MAX_RETRIES: usize = 0;
            fn label() -> &'static str { "bad" }
        }
    }
}
