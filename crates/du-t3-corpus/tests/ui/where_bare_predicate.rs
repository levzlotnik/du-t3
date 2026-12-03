//! A bare `where` predicate without a subject that is not the kernel
//! `AssertEq<L, R>` judgement cannot be placed on a Rust `where` clause; it
//! is rejected with a spanned `compile_error!` asking for `Subject: Bound`.
//! EXPECT_SUBSTRING: `where` predicates need a subject
//! EXPECT_SUBSTRING: `Subject: Bound`

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BareWhere<N: Nat::AsTrait>: Nat::AsTrait
    where
        Nat::AsTrait,
    {
        N
    }
}
