//! Non-exhaustive `match` inside `zfn as Sig`: omitting `Nil` triggers `E0046`
//! on the `_match_0_check` witness.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Nil`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn as ListBinOp BadOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> => Cons<T, Head, L2>,
        }
    }
}
