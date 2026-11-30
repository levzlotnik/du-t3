//! Unknown top-level keyword inside `dtt!` (such as the removed `theorem`
//! form) fails with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: expected `zenum`, `zstruct`, `decl`, or `zfn`

use dtt_macros::dtt;

dtt! {
    theorem Removed {}
}
