//! Bare arity-2 `where IsDefEq<A, B>` is rejected: `where` clauses require
//! standard Rust `Subject: Bound` form (`A: IsDefEq<B>`).
//! EXPECT_SUBSTRING: `where` predicates need a subject: write `Subject: Bound`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadWhere<N: Nat::AsTrait>: Nat::AsTrait
    where
        IsDefEq<N, Nat::Zero>,
    {
        N
    }
}
