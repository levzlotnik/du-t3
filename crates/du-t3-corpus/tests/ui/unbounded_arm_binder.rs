//! EXPECT_SUBSTRING: match arm field binder `P` requires an explicit bound
//! EXPECT_ABSENT: E0425

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// A domain whose constructor carries a bounded field.
    zenum Tagged {
        Pos<P: TNat::Value>,
    }

    /// The arm copies the bare binder `P` without a bound annotation.
    zfn Peek<N: TNat::Value>: TNat::Value {
        use Tagged::intro::*;
        match N as Tagged::Value {
            Tagged::Pos<P> => P,
        }
    }
}
