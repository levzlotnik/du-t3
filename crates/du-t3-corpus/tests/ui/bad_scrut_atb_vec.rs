//! Writing a false ATB index in `match V as Vec::AsTrait<T, N: Nat::AsTrait = Nat::Zero>`
//! when `V` has `N = Nat::Succ<K>` is caught by `_scrut_atb_check` with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadScrutAtb<
        T: Type,
        K: Nat::AsTrait,
        V: du_t3_corpus::Vec::AsTrait<T, N = Nat::Succ<K>>,
    >: Nat::AsTrait {
        use du_t3_corpus::Vec::intro::*;
        match V as du_t3_corpus::Vec::AsTrait<T, N: Nat::AsTrait = Nat::Zero> {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Zero,
        }
    }
}
