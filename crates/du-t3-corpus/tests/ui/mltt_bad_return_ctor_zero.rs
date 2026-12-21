//! Non-vacuous constructor return check (`BadReturnCtor` zeroary): returning
//! `TNat::Zero` from a function declared to return `TBool::Value` fails at
//! definition time with `E0277`.
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zfn BadReturnZero<N: TNat::Value>: TBool::Value {
        TNat::Zero
    }
}
