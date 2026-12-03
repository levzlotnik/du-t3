//! Bad `let` bound inside a `ComputeBlock` with a direct (non-recursive) RHS
//! fails with `E0277`.
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadLetDirect<N: Nat::AsTrait>: Nat::AsTrait {
        {
            let S: Mode::AsTrait = Nat::Zero;
            N
        }
    }
}
