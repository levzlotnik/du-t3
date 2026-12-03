//! Bad `let` bound inside a `ComputeBlock` whose RHS is a recursive callee
//! (`Double::Call<N>`): under `Body: Eval<AllArgs...>`, rustc reports the exact
//! `E0271` + `E0277` mismatch directly without `E0275` overflow.
//! EXPECT_ERROR: E0271
//! EXPECT_ERROR: E0277
//! EXPECT_CONTAINS: Mode::AsType

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadLetRecursive<N: Nat::AsTrait>: Nat::AsTrait {
        {
            let S: Mode::AsTrait = Double::Call<N>;
            N
        }
    }
}
