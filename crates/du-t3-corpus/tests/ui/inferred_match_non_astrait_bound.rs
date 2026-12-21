//! An inferred `match` on a variable whose bound is not a `Domain::Value<...>`
//! judgement (`H: OfType<T>`) is rejected with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: cannot infer the scrutinee type of `H`
//! EXPECT_SUBSTRING: is not `Domain::Value<...>`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadInfer<T: Type, H: OfType<T>>: Mode::Value {
        use Mode::intro::*;
        match H {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
