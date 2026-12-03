//! Non-exhaustive match on indexed `zenum Vec`: omitting `VNil` fails with
//! `E0046` on `_match_0_check`.
//! EXPECT_ERROR: E0046
//! EXPECT_CONTAINS: missing: `VNil`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadVec<T: Type, V: du_t3_corpus::Vec::AsTrait<T>>: Nat::AsTrait {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
