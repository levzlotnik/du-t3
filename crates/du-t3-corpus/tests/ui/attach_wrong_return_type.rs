//! Definition-time return-type mismatch on an ad-hoc attachment (zero call
//! sites): attaching a `Mode`-returning `zfn` to `NatOp` fails immediately on
//! `NatOp::ReturnCheck` with `E0277`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Nat::AsTrait

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn AlwaysFast<N: Nat::AsTrait>: Mode::AsTrait {
        Mode::Fast
    }
    impl<N: Nat::AsTrait> AlwaysFast<N> as NatOp(N);
}
