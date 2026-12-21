//! Growing recursion (`Succ<K> => Grow<Succ<Succ<K>>>`) lowers through `below`
//! and is rejected AT DEFINITION TIME by `rustc` with `E0277` (zero call sites!):
//! `Succ<Succ<K>>` is not a structurally smaller sub-term available in `__Below`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: not a structurally smaller sub-term

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Grow<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => Grow<TNat::Succ<TNat::Succ<K>>>,
        }
    }
}
