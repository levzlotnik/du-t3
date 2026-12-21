//! An inferred `match` whose scrutinee is a name that is not an in-scope
//! variable is rejected with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: cannot infer the scrutinee type of `Q`
//! EXPECT_SUBSTRING: it is not an in-scope variable
//! EXPECT_SUBSTRING: write `match Q as Dom::Value<...>`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn UnknownScrut<N: Nat::Value>: Mode::Value {
        use Mode::intro::*;
        match Q {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
