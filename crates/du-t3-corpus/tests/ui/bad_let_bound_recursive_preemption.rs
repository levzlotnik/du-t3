//! Bad `let` bound inside a `ComputeBlock` whose RHS is a recursive callee
//! (`Double<N>`): rustc reports the exact `E0277` mismatch directly without
//! `E0275` overflow.
//! EXPECT_ERROR: E0277
//! EXPECT_ABSENT: E0275
//! EXPECT_SUBSTRING: Mode::Canonical

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    use zfn du_t3_corpus::Double;
    zfn BadLetRecursive<N: Nat::Value>: Nat::Value {
        {
            let S: Mode::Value = Double<N>;
            N
        }
    }
}
