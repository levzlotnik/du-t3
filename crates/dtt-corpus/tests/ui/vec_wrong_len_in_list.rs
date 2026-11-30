//! Storing a 1-element `Vec` inside `List<Vec::AsType<Nat, Two>>` fails with
//! `E0271` because the inferred `AsType` length does not match `Two`.
//! EXPECT_ERROR: E0271

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt_corpus::*;

type One = Nat::Succ<Nat::Zero>;
type Two = Nat::Succ<One>;
type Vec1 = dtt_corpus::Vec::VCons<Nat::AsType, One, dtt_corpus::Vec::VNil<Nat::AsType>>;

pub fn trigger() {
    fn check<L: List::AsTrait<dtt_corpus::Vec::AsType<Nat::AsType, Two>>>() {}
    check::<
        List::Cons<
            dtt_corpus::Vec::AsType<Nat::AsType, Two>,
            Vec1,
            List::Nil<dtt_corpus::Vec::AsType<Nat::AsType, Two>>,
        >,
    >();
}
