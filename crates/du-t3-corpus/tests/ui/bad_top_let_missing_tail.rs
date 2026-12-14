//! A top-level `let` sequence directly inside a `zfn` body with no trailing
//! result expression or `match` is rejected at parse time with a spanned
//! `compile_error!`.
//! EXPECT_SUBSTRING: a compute block must end in a result expression or `match`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn TopLetMissingTail<N: Nat::AsTrait>: Nat::AsTrait {
        let X: Nat::AsTrait = N;
    }
}
