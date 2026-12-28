//! Non-vacuous direct return check (`BadReturn`): returning `TNat::Add<N, N>`
//! from a function declared to return `TBool::Value` fails at definition time
//! with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    use TNat::Add is zfn;
    zfn BadReturn<N: TNat::Value>: TBool::Value {
        TNat::Add<N, N>
    }
}
