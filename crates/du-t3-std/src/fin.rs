//! `Fin`: bounded natural numbers `0 .. N`, indexed by their bound.

use du_t3_core::prelude::*;

use super::Nat;

du_t3_macros::program! {
    /// The bounded naturals `0 .. N`: `Fin<N>` has exactly `N` inhabitants.
    zenum Fin: <N: Nat::AsTrait> -> Type {
        FZero<K: Nat::AsTrait> => Fin::AsTrait<N = Nat::Succ<K>>,
        FSucc<I: Fin::AsTrait<N = K>> => Fin::AsTrait<N = Nat::Succ<K>>,
    }

    impl Fin {
        /// Bounded literal: `Fin::lit!(2 below 5)` is the second element of
        /// `Fin<5>`. Every path is `$crate`-relative, so the macro works from
        /// any crate without `Fin` in scope.
        pub macro_rules! lit {
            ($i:literal below $b:literal) => {
                $crate::__du_t3_builtins::builtin_fin_lit!($i below $b, $crate::Fin::FZero, $crate::Fin::FSucc, $crate::Nat::Zero, $crate::Nat::Succ)
            };
        }
    }
}
