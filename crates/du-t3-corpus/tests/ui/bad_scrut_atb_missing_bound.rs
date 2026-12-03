//! An ATB index binding written without `: Bound` on an index that `Vec`
//! declares *with* a bound (`N = V::N` against `<N: Nat::AsTrait>`) leaves the
//! exhaustiveness witness's motive parameter unbounded. rustc then reports the
//! declared bound at the witness's `type N = N`: nothing is inferred from the
//! written value, and `Vec::Motive`'s own `type N: Nat::AsTrait` does the
//! checking. Write `N: Nat::AsTrait = V::N` (or bind an index declared
//! unbounded) instead.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: required by a bound in
//! EXPECT_SUBSTRING: Motive::N

du_t3::setup!();
use du_t3_corpus::Nat;

du_t3::program! {
    zfn MissingIndexBound<T: Type, V: du_t3_corpus::Vec::AsTrait<T>>: Nat::AsTrait {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::AsTrait<T, N = V::N> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
