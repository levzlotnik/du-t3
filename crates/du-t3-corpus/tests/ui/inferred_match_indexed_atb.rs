//! `match V` on an external indexed variable without an explicit `: Bound` on
//! its index is rejected at macro-expansion time with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: missing index bound metadata

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn TailOfNonEmpty<
        T: Type,
        K: Nat::Value,
        V: du_t3_corpus::Vec::Value<T, N = Nat::Succ<K>>,
    >: Nat::Value {
        use super::Vec::intro::*;
        match V {
            VNil<T> => Nat::Zero,
            VCons<T, Head: OfType<T>, Tail: du_t3_corpus::Vec::Value<T>> => Nat::Succ<K>,
        }
    }
}
