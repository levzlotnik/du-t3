//! An inferred `match` on a variable whose bound is not a `Domain::AsTrait<...>`
//! point judgement (`H: TypeCheck<T>`) is rejected with a spanned
//! `compile_error!`; write `match H as Dom::AsTrait<...>` instead.
//! EXPECT_SUBSTRING: cannot infer the scrutinee type of `H`
//! EXPECT_SUBSTRING: is not `Domain::AsTrait<...>`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadInfer<T: Type, H: TypeCheck<T>>: Mode::AsTrait {
        use Mode::intro::*;
        match H {
            Fast => Safe,
            Safe => Fast,
        }
    }
}
