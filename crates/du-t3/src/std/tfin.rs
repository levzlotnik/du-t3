//! `TFin`: bounded natural numbers `0 .. N`, indexed by their bound.

use du_t3_core::prelude::*;

use super::TNat;

du_t3_macros::program! {
    /// The bounded naturals `0 .. N`: `TFin<N>` has exactly `N` inhabitants.
    zenum TFin: <N: TNat::AsTrait> -> Type {
        FZero<K: TNat::AsTrait> => TFin::AsTrait<N = TNat::Succ<K>>,
        FSucc<I: TFin::AsTrait<N = K>> => TFin::AsTrait<N = TNat::Succ<K>>,
    }

    impl TFin {
        /// Bounded literal: `TFin::lit!(2 below 5)` is the second element of
        /// `TFin<5>`. Every path is `$crate`-relative, so the macro works from
        /// any crate without `TFin` in scope.
        pub macro_rules! lit {
            ($i:literal below $b:literal) => {
                $crate::builtin_fin_lit!($i below $b, $crate::std::TFin::FZero, $crate::std::TFin::FSucc, $crate::std::TNat::Zero, $crate::std::TNat::Succ)
            };
        }

        /// Runtime reification of a bounded index: its numeric index and the
        /// bound it was built under.
        pub trait Reify {
            /// The index's value.
            const INDEX: usize;
            /// The exclusive upper bound of the index.
            const BOUND: usize;
        }

        impl<K: TNat::AsTrait + TNat::Reify> Reify for FZero<K> {
            const INDEX: usize = 0;
            const BOUND: usize = K::VALUE + 1;
        }

        impl<I: TFin::AsTrait + Reify> Reify for FSucc<I> {
            const INDEX: usize = I::INDEX + 1;
            const BOUND: usize = I::BOUND + 1;
        }

        /// Reifies `I` as its numeric index at compile time.
        pub const fn to_usize<I: Reify>() -> usize {
            I::INDEX
        }

        /// Reifies `I` as its exclusive upper bound at compile time.
        pub const fn bound<I: Reify>() -> usize {
            I::BOUND
        }
    }
}
