//! Anonymous `?` holes are rejected at macro-expansion time with a spanned
//! `compile_error!`.
//!
//! EXPECT_SUBSTRING: du_t3::program!: anonymous `?` holes are not supported; name the hole as `?name`

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Bad<N: TNat::AsTrait>: TNat::AsTrait {
        ?
    }
}
