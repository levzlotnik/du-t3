//! The old `zfn as Sig` syntax has been removed.
//! EXPECT_SUBSTRING: `zfn as Sig` has been removed

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn as NatOp OldStyle<N: Nat::Value>: Nat::Value {
        N
    }
}
