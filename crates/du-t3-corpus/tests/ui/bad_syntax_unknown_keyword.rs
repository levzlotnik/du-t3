//! Unknown top-level keyword inside `du_t3::program!` (such as the removed
//! `theorem` form) fails with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: expected `zenum`, `zstruct`, `decl`, or `zfn`

du_t3::program! {
    theorem Removed {}
}
