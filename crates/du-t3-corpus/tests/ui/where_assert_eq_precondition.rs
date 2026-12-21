//! A `zfn` `where ...: IsDefEq<...>` precondition is checked at the call site:
//! `AddOneId` requires `Add<N, One>: IsDefEq<N>`, which is false for `One`,
//! so evaluating the call fails with `E0271`.
//! EXPECT_ERROR: E0271
//! EXPECT_SUBSTRING: IsDefEq

du_t3::setup!();
use du_t3_corpus::*;

type One = Nat::Succ<Nat::Zero>;

pub fn call_with_false_precondition() {
    fn force<T: HasEval>() {}
    force::<AddOneId<One>>();
}
