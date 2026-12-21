//! External indexed-domain match missing explicit index bound metadata
//! (`match V as TVec::Value<T, N = TNat::Zero>` without `: TNat::Value`) is
//! rejected at macro-expansion time with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: missing index bound metadata

du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    zfn Missing<T: Type, V: TVec::Value<T>>: TNat::Value {
        match V as TVec::Value<T, N = TNat::Zero> {
            TVec::VNil<T> => TNat::Zero,
            TVec::VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
        }
    }
}
