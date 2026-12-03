//! An inferred `match` whose scrutinee is a name that is not an in-scope
//! variable (not a `zfn` parameter, an arm binding, or a `let` binding) is
//! rejected with a spanned `compile_error!` naming the variable and the
//! required explicit form.
//! EXPECT_SUBSTRING: cannot infer the scrutinee type of `Q`
//! EXPECT_SUBSTRING: it is not an in-scope variable
//! EXPECT_SUBSTRING: write `match Q as Dom::AsTrait<...>`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn UnknownScrut<N: Nat::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        match Q {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
