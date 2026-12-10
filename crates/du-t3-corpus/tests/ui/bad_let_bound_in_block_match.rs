//! A bad `let` bound inside `{ let ...; match ... }` is reported directly on
//! the `let` (`Double::Call<N>` is a `Nat`, not a `Mode`) with no `E0275`
//! overflow: the block's `where`-clause spells the `let` by its right-hand
//! side and the tail `match` dispatches on it.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Mode::HasElim
//! EXPECT_ABSENT: E0275

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadLetBlockMatch<N: Nat::AsTrait>: Mode::AsTrait {
        {
            let S: Mode::AsTrait = Double::Call<N>;
            match S {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }
}
