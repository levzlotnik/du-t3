//! Definition-time dependent-codomain mismatch on an ad-hoc attachment (zero
//! call sites): attaching a `Nat`-returning `zfn` to `DepPi<N>:
//! TypeCheck<Fam::Call<N>>` fails immediately on `DepPi::ReturnCheck`.
//! EXPECT_ERROR: E0271
//! EXPECT_SUBSTRING: IsDefEq

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn AlwaysZero<N: Nat::AsTrait>: Nat::AsTrait {
        Nat::Zero
    }
    impl<N: Nat::AsTrait> AlwaysZero<N> as DepPi(N)
    where
        (): Fam::CanCall<N>;
}
