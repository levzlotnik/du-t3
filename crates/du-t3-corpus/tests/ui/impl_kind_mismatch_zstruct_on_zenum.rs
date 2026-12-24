//! An `impl zstruct Dom` block cannot attach to a `zenum` declared in the
//! same `du_t3::program!` block: the kind tag must match the target's kind.
//! EXPECT_SUBSTRING: cannot attach to a `zenum`

du_t3::setup!();

du_t3::program! {
    zenum Flag {
        On,
        Off,
    }

    impl zstruct Flag {
        /// A record field that could only ever merge into a `zstruct`.
        pub const TAG: &'static str = "flag";
    }
}
