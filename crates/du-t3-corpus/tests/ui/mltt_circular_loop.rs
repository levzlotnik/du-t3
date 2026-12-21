//! Circular direct self-call `zfn Loop<N: TNat::Value>: TBool::Value { Loop<N> }`
//! cannot forge any `TBool::Value` or pass `IsDefEq`: fails with `E0391`.
//! EXPECT_ERROR: E0391

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zfn Loop<N: TNat::Value>: TBool::Value {
        Loop<N>
    }
}

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

pub fn trigger() {
    assert_defeq::<Loop<TNat::Zero>, TBool::True>();
}
