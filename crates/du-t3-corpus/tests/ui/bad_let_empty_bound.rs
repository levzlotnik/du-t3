//! A `let` binding with an empty bound (`let X: = N;`, nothing between `:`
//! and `=`) is rejected at parse time with a spanned `compile_error!`: the
//! bound is what `ComputeBlock` checks the right-hand side against, so it
//! can never be omitted.
//! EXPECT_SUBSTRING: expected bound after `:` in `let` binding

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn EmptyLetBound<N: Nat::AsTrait>: Nat::AsTrait {
        {
            let X: = N;
            X
        }
    }
}
