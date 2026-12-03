//! Non-exhaustive `match` on a `zenum`: omitting `Cons` triggers `E0046` on
//! the `_match_0_check` `Unit`-motive matcher witness.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Cons`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadListLen<T: Type, L: List::AsTrait<T>>: Nat::AsTrait {
        use List::intro::*;
        match L as List::AsTrait<T> {
            Nil<T> => Nat::Zero,
        }
    }
}
