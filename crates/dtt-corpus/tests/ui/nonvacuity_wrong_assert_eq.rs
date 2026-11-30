//! Non-vacuity control: a false `AssertEq` fails with `E0277` after
//! genuinely normalizing the recursive higher-order `MapNat` call.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: AssertEq

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type List012 = List::Cons<
    Nat::AsType,
    Zero,
    List::Cons<Nat::AsType, One, List::Cons<Nat::AsType, Two, List::Nil<Nat::AsType>>>,
>;

fn assert_defeq<L: AssertEq<R>, R>() {}

pub fn wrong_assertion() {
    assert_defeq::<MapNat::Call<Double::AsTerm, List012>, List012>();
}
