//! Bad scrutinee type on an expression scrutinee: matching on
//! `Double::Call<N>` (which has type `Nat::AsTrait`) as `Mode::AsTrait`.
//! Under `Body: Eval<AllArgs...>`, plain `rustc` reports `E0271` + `E0277`
//! directly; `du-t3-driver` Phase 2B preempts with a single `[dtt]` scrutinee
//! mismatch diagnostic before `analysis` runs.
//! EXPECT_ERROR: E0271
//! EXPECT_ERROR: E0277
//! EXPECT_CONTAINS: Mode::AsType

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
