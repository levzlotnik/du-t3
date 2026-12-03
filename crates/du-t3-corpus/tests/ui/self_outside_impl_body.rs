//! The `Self` receiver only exists inside an associated `zfn` of an
//! `impl Dom { ... }` block. A `Self` in the body of a top-level `zfn` is
//! reported on its own span.
//! EXPECT_SUBSTRING: the `Self` receiver is only available in an associated `zfn` inside `impl Dom { ... }`

du_t3::setup!();

du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    zfn Identity<N: Nat::AsTrait>: Nat::AsTrait {
        Nat::Succ<Self>
    }
}
