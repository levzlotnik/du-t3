//! Storing a 1-element `Vec` inside `List<Vec::AsType<Nat, Two>>` fails with
//! `E0271` because the inferred `AsType` length does not match `Two`.
//! EXPECT_ERROR: E0271 | E0277

use du_t3_corpus::*;

type One = Nat::Succ<Nat::Zero>;
type Two = Nat::Succ<One>;
type Vec1 = du_t3_corpus::Vec::VCons<Nat::AsType, One, du_t3_corpus::Vec::VNil<Nat::AsType>>;

pub fn trigger() {
    fn check<L: List::Value<du_t3_corpus::Vec::AsType<Nat::AsType, Two>>>() {}
    check::<
        List::Cons<
            du_t3_corpus::Vec::AsType<Nat::AsType, Two>,
            Vec1,
            List::Nil<du_t3_corpus::Vec::AsType<Nat::AsType, Two>>,
        >,
    >();
}
