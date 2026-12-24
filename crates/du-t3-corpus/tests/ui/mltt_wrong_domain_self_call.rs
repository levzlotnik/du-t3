//! Wrong-domain recursive self-call: `A::Step` calling unrelated `B::Step`
//! (same short name `Step`) is NOT misrecognized as a self-call and fails at
//! definition time with `E0271` or `E0277`.
//! EXPECT_ERROR: E0271 | E0277

du_t3::setup!();

du_t3::program! {
    zenum A {
        AZero,
        ASucc<X: A::Value>,
    }

    zenum B {
        BZero,
        BSucc<X: B::Value>,
    }

    impl zenum A {
        zfn Step<Self: A::Value>: A::Value {
            match Self {
                A::AZero => A::AZero,
                A::ASucc<X: A::Value> => B::Step<B::BZero>,
            }
        }
    }

    impl zenum B {
        zfn Step<Self: B::Value>: B::Value {
            Self
        }
    }
}
