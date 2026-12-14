//! A top-level `let` binding directly inside a `zfn` body with an empty bound
//! (`let X: = N;`) is rejected at parse time with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: expected bound after `:` in `let` binding

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn TopEmptyLetBound<N: Nat::AsTrait>: Nat::AsTrait {
        let X: = N;
        X
    }
}
