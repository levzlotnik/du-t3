//! Wrong field bound in a match arm: binding `Head: Nat::AsTrait` when
//! matching on polymorphic `List::AsTrait<T>` fails on the `Matcher` GAT bound
//! with `E0271`.
//! EXPECT_ERROR: E0271

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadFieldBound<T: Type, L: List::AsTrait<T>>: List::AsTrait<T> {
        use List::intro::*;
        match L as List::AsTrait<T> {
            Nil<T> => Nil<T>,
            Cons<T, Head: Nat::AsTrait, Tail: List::AsTrait<T>> => Tail,
        }
    }
}
