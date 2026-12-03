//! An inferred `match` on an unbounded variable (declared `<X>` with no bound)
//! is rejected with a spanned `compile_error!` that names the variable and
//! the required explicit form — never an empty bound in the message.
//! EXPECT_SUBSTRING: cannot infer match scrutinee type for unbounded variable `X`
//! EXPECT_SUBSTRING: write `match X as Dom::AsTrait<...>`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn UnboundedScrut<N: Nat::AsTrait, X>: Mode::AsTrait {
        use Mode::intro::*;
        match X {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
