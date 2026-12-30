//! A tuple `match` missing an inner constructor arm fails with `E0046` via
//! the desugared nested `Matcher` trait.
//! EXPECT_ERROR: E0046

du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    zfn MissingInner<A: TBool::Value, B: TBool::Value>: TBool::Value {
        match (A as TBool::Value, B as TBool::Value) {
            (TBool::True, TBool::True) => TBool::True,
            (TBool::False, TBool::True) => TBool::False,
            (TBool::False, TBool::False) => TBool::False,
        }
    }
}
