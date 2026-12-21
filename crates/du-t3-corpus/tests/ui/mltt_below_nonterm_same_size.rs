//! Same-size recursion (`Zero => Spin<Zero>`, `Succ<K> => Spin<Succ<K>>`)
//! lowers through `below` and is rejected AT DEFINITION TIME by `rustc` with
//! `E0277` (zero call sites!): neither `Zero` nor `Succ<K>` is a strictly
//! smaller sub-term available in `__Below`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: not a structurally smaller sub-term

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Spin<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => Spin<TNat::Zero>,
            TNat::Succ<K: TNat::Value> => Spin<TNat::Succ<K>>,
        }
    }
}
