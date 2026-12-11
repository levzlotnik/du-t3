//! Rust keywords cannot be used as unescaped hole names (`?type`, `?match`, ...).
//!
//! EXPECT_SUBSTRING: du_t3::program!: hole name `?type` is a Rust keyword and cannot be used as a hole name

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn KeywordHole<N: TNat::AsTrait>: TNat::AsTrait {
        ?type
    }
}
