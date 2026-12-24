//! An `impl zenum Dom` block cannot attach to a `zstruct` declared in the
//! same `du_t3::program!` block: the kind tag must match the target's kind.
//! EXPECT_SUBSTRING: cannot attach to a `zstruct`

du_t3::setup!();

du_t3::program! {
    zstruct Box2<A: Type> {
        type Fst: OfType<A>;
        type Snd: OfType<A>;
    }

    impl zenum Box2 {
        /// A constant that could only ever merge into a `zenum` module.
        pub const TAG: &'static str = "box2";
    }
}
