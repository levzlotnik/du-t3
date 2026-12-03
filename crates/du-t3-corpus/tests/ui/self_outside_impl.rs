//! The `Self` receiver only exists inside an associated `zfn` of an
//! `impl Dom { ... }` block; a top-level `zfn` must spell out its bounds.
//! EXPECT_SUBSTRING: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`

du_t3::setup!();

du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    zfn Identity<Self>: Nat::AsTrait {
        Self
    }
}
