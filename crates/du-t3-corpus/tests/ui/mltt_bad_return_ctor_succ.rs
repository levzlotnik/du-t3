//! Non-vacuous constructor return check (`BadReturnCtor` unary): returning
//! `TNat::Succ<N>` from a function declared to return `TBool::Value` fails at
//! definition time with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zfn BadReturnSucc<N: TNat::Value>: TBool::Value {
        TNat::Succ<N>
    }
}
