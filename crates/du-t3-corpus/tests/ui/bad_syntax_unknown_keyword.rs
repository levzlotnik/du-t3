//! Unknown top-level keyword inside `du_t3::program!` fails with a spanned
//! `compile_error!`.
//! EXPECT_SUBSTRING: expected `zenum`, `zstruct`, `decl`, or `zfn`

du_t3::program! {
    unknown_keyword Here {}
}
