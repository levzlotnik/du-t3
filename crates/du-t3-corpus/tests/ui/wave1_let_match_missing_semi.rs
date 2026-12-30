//! A `let` binding whose RHS is a `match` must end with a trailing `;`.
//! EXPECT_SUBSTRING: after `match` in `let` binding

du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    zfn MissingSemi<B: TBool::Value>: TBool::Value {
        let X: TBool::Value = match B {
            TBool::True => TBool::True,
            TBool::False => TBool::False,
        }
        X
    }
}
