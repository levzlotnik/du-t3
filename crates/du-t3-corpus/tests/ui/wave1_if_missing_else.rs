//! An `if` expression inside `zfn` without an `else` branch is rejected with a
//! spanned `compile_error!`.
//! EXPECT_SUBSTRING: expected `else` after `if` branch

du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    zfn MissingElse<B: TBool::Value>: TBool::Value {
        if B {
            TBool::True
        }
    }
}
