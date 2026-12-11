//! Raw identifier `?r#x` collides with `?x` in the same `zfn` and is rejected
//! as a duplicate hole name.
//!
//! EXPECT_SUBSTRING: du_t3::program!: duplicate hole name `?r#x` in the same function

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn RawDupHole<N: TNat::AsTrait>: TNat::AsTrait {
        match N {
            TNat::Zero => ?x,
            TNat::Succ<K: TNat::AsTrait> => ?r#x,
        }
    }
}
