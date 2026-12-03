//! A `zfn` `where AssertEq<...>` precondition is checked at the call site:
//! `AddOneId` requires `Add::Call<N, One> == N`, which is false for `One`, so
//! the call fails with `E0277`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: AssertEq

du_t3::setup!();
use du_t3_corpus::*;

type One = Nat::Succ<Nat::Zero>;

pub fn call_with_false_precondition() {
    fn force<T>() {}
    force::<AddOneId::Call<One>>();
}
