//! `match V` on an indexed variable inherits its parameter bound's index
//! binding verbatim. A binding written without `: Bound` bounds nothing: the
//! `_match_0::Motive` declares its motive parameter unbounded, and
//! `Vec::Motive`'s own `type N: Nat::AsTrait` checks it — here with `E0277`,
//! since the inherited `N = Nat::Succ<K>` carries no bound (supplying it
//! requires the explicit form `match V as Vec::AsTrait<T, N: Nat::AsTrait =
//! Nat::Succ<K>>`).
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Nat::AsTrait

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn TailOfNonEmpty<
        T: Type,
        K: Nat::AsTrait,
        V: du_t3_corpus::Vec::AsTrait<T, N = Nat::Succ<K>>,
    >: Nat::AsTrait {
        use super::Vec::intro::*;
        match V {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Succ<K>,
        }
    }
}
