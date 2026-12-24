//! `impl Nat` cannot attach to a `zenum Nat` declared in a different
//! `du_t3::program!` block (nor to one imported from an upstream crate).
//! EXPECT_SUBSTRING: impl block target `Nat` must be a `zenum` or `zstruct` declared in the same `du_t3::program!` block

du_t3::setup!();

du_t3::program! {
    zenum Nat {
        Zero,
        Succ<N: Nat::Value>,
    }
}

du_t3::program! {
    impl zenum Nat {
        pub const NAME: &'static str = "Nat";
    }
}
