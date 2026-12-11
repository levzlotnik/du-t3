//! The old `zfn as Sig` syntax has been removed in favor of standalone `zfn`
//! plus ad-hoc `impl<...> [Name =] Zfn<...> as Sig<...>(...);` attachments.
//! EXPECT_SUBSTRING: `zfn as Sig` has been removed

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn as NatOp OldStyle<N: Nat::AsTrait>: Nat::AsTrait {
        N
    }
}
