//! Duplicate `?name` holes in the same `zfn` are rejected at macro-expansion
//! time with a spanned `compile_error!`.
//!
//! EXPECT_SUBSTRING: du_t3::program!: duplicate hole name `?x` in the same function

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn DupHole<N: TNat::AsTrait>: TNat::AsTrait {
        match N {
            TNat::Zero => ?x,
            TNat::Succ<K: TNat::AsTrait> => ?x,
        }
    }
}
