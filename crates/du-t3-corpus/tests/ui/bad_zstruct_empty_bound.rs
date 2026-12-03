//! A `zstruct` `type` item with an empty bound (`type Tag:;`) is rejected at
//! parse time with a spanned `compile_error!`, so no dangling bound can
//! reach the record's `Interface` or `AsTrait` traits.
//! EXPECT_SUBSTRING: expected bound after `:` in zstruct item

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zstruct BadRecord {
        type Tag:;
        const WIDTH: usize;
    }
}
