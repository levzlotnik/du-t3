//! Non-exhaustive `match` inside a function attached to `ListBinOp`: omitting
//! `Nil` triggers `E0046` directly on `_match_0::Matcher`.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `Nil`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L1 as List::AsTrait<T> {
            Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> => Cons<T, Head, L2>,
        }
    }
    impl<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>
        BadOp<T, L1, L2> as ListBinOp<T = T>(L1, L2);
}
