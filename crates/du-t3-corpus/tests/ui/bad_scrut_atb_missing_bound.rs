//! An ATB index binding written without `: Bound` on an external indexed
//! domain (`N = V::N`) is rejected at macro-expansion time with a spanned
//! `compile_error!`.
//! EXPECT_SUBSTRING: missing index bound metadata

du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn MissingIndexBound<T: Type, V: du_t3_corpus::Vec::Value<T>>: Nat::Value {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::Value<T, N = V::N> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: OfType<T>, Tail: du_t3_corpus::Vec::Value<T>> => Nat::Zero,
        }
    }
}
