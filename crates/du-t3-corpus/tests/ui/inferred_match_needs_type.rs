//! An inferred `match` on a compound expression (not an in-scope variable) is
//! rejected with a spanned `compile_error!` naming the required `as` type.
//! EXPECT_SUBSTRING: requires an explicit scrutinee type
//! EXPECT_SUBSTRING: `match <expr> as Dom::AsTrait<...>`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn NeedsScrutType<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        use Mode::intro::*;
        match Double::Call<N> {
            Zero => Fast,
            Succ<K: Nat::AsTrait> => Safe,
        }
    }
}
