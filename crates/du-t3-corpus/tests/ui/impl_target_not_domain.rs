//! An `impl Dom { ... }` block cannot target a `zfn` or `decl zfn`: only a
//! `zenum` or `zstruct` declared in the same `du_t3::program!` block takes
//! attached items.
//! EXPECT_SUBSTRING: impl block target `Double` must be a `zenum` or `zstruct` declared in the same `du_t3::program!` block

du_t3::setup!();

du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    zfn Double<N: Nat::AsTrait>: Nat::AsTrait {
        Nat::Succ<Nat::Succ<N>>
    }

    impl Double {
        pub const NAME: &'static str = "Double";
    }
}
