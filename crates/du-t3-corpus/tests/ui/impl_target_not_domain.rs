//! An `impl Dom { ... }` block cannot target a `zfn`: only a `zenum` or
//! `zstruct` declared in the same `du_t3::program!` block takes attached items.
//! EXPECT_SUBSTRING: impl block target `Double` must be a `zenum` or `zstruct` declared in the same `du_t3::program!` block

du_t3::setup!();

du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::Value>,
    }

    zfn Double<N: Nat::Value>: Nat::Value {
        Nat::Succ<Nat::Succ<N>>
    }

    impl zenum Double {
        pub const NAME: &'static str = "Double";
    }
}
