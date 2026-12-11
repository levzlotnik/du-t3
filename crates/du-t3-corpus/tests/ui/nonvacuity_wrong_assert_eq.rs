//! Non-vacuity control: a false `IsDefEq` fails with `E0271` after
//! genuinely normalizing the recursive higher-order `MapNat` call.
//! EXPECT_ERROR: E0271
//! EXPECT_SUBSTRING: IsDefEq

du_t3::setup!();
use du_t3_corpus::*;

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type List012 = List::Cons<
    Nat::AsType,
    Zero,
    List::Cons<Nat::AsType, One, List::Cons<Nat::AsType, Two, List::Nil<Nat::AsType>>>,
>;

fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

pub fn wrong_assertion() {
    assert_defeq::<MapNat::Call<NatOp::Lambda<Double::AsTerm>, List012>, List012>();
}
