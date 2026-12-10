//! Bad scrutinee type on an expression scrutinee: matching on
//! `Double::Call<N>` (which has type `Nat::AsTrait`) as `Mode::AsTrait`.
//! Under the `CanCall` cascade, plain `rustc` reports `E0277` directly on
//! `Mode::HasElim` (noting `Nat::HasElim` is implemented instead).
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Mode::HasElim

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadExprScrut<N: Nat::AsTrait>: Mode::AsTrait {
        use Mode::intro::*;
        match Double::Call<N> as Mode::AsTrait {
            Fast => Fast,
            Safe => Safe,
        }
    }
}
