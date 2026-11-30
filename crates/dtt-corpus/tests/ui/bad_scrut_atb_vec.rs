//! Writing a false ATB index in `match V as Vec::AsTrait<T, N: Nat::AsTrait = Nat::Zero>`
//! when `V` has `N = Nat::Succ<K>` is caught by `_scrut_atb_check` with `E0271`.
//! EXPECT_ERROR: E0271

#![allow(non_snake_case, non_camel_case_types, type_alias_bounds)]

use dtt::prelude::*;
use dtt_corpus::*;
use dtt_macros::dtt;

dtt! {
    zfn BadScrutAtb<
        T: Type,
        K: Nat::AsTrait,
        V: dtt_corpus::Vec::AsTrait<T, N = Nat::Succ<K>>,
    >: Nat::AsTrait {
        use dtt_corpus::Vec::intro::*;
        match V as dtt_corpus::Vec::AsTrait<T, N: Nat::AsTrait = Nat::Zero> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: dtt_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
