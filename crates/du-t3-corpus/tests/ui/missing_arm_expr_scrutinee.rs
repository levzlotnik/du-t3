//! Non-exhaustive `match` on an expression scrutinee: omitting `Succ` in
//! `match Double::Call<N> as Nat::AsTrait` fails with `E0046` on the
//! `_match_1_check` `Unit`-motive witness.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Succ`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn MissingExprScrutArm<N: Nat::AsTrait>: Mode::AsTrait {
        use Nat::intro::*;
        match Double::Call<N> as Nat::AsTrait {
            Zero => Mode::Fast,
        }
    }
}
