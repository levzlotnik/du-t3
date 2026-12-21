//! Non-vacuous nested argument check (`BadNestedArg`): passing `TBool::True`
//! to `TNat::EqNat<TBool::True, B>` fails at definition time with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    zfn BadNestedArg<B: TNat::Value>: TBool::Value {
        TNat::EqNat<TBool::True, B>
    }
}
