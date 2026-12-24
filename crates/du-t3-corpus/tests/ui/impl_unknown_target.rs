//! An `impl Dom { ... }` block whose target is not declared in the same
//! `du_t3::program!` block fails with a spanned `compile_error!` anchored on
//! the target name.
//! EXPECT_SUBSTRING: impl block target `Missing` must be a `zenum` or `zstruct` declared in the same `du_t3::program!` block

du_t3::program! {
    impl zenum Missing {
        /// The name of a domain that was never declared.
        pub fn name() -> &'static str {
            "missing"
        }
    }
}
