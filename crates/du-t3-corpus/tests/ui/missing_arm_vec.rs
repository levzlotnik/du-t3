//! Non-exhaustive match on indexed `zenum Vec`: omitting `VNil` fails with
//! `E0046` directly on `_match_0::Matcher`.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `VNil`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadVec<T: Type, V: du_t3_corpus::Vec::Value<T>>: Nat::Value {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::Value<T, N: Nat::Value = V::N> {
            VCons<T, Head: OfType<T>, Tail: du_t3_corpus::Vec::Value<T>> => Nat::Zero,
        }
    }
}
