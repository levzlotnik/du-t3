//! `TFin`: bounded natural numbers `0 .. N`, indexed by their bound.

use du_t3_core::prelude::*;

use super::TNat;

du_t3_macros::program! {
    /// The bounded naturals `0 .. N`: `TFin<N>` has exactly `N` inhabitants.
    zenum TFin: <N: TNat::Value> -> Type {
        FZero<K: TNat::Value> => TFin::Value<N = TNat::Succ<K>>,
        FSucc<I: TFin::Value<N = K>> => TFin::Value<N = TNat::Succ<K>>,
    }

    impl zenum TFin {
        /// Bounded literal: `TFin::lit!(2 below 5)` is the second element of
        /// `TFin<5>`. Every path is `$crate`-relative, so the macro works from
        /// any crate without `TFin` in scope.
        pub macro_rules! lit {
            ($i:literal below $b:literal) => {
                $crate::builtin_fin_lit!($i below $b, $crate::std::TFin::FZero, $crate::std::TFin::FSucc, $crate::std::TNat::Zero, $crate::std::TNat::Succ)
            };
        }

        /// Forget the upper bound of a `TFin` index, returning its `TNat` value.
        zfn ToNat<Self>: TNat::Value {
            use TFin::intro::*;
            match Self as TFin::Value<N: TNat::Value = Self::N> {
                FZero<K: TNat::Value> => TNat::Zero,
                FSucc<I: TFin::Value> => TNat::Succ<ToNat<I>>,
            }
        }

        /// Widen the exclusive upper bound of a `TFin<N>` index to `TFin<Succ<N>>`
        /// without changing its numeric value.
        zfn Weaken<Self>: TFin::Value<N = TNat::Succ<Self::N>> {
            use TFin::intro::*;
            match Self as TFin::Value<N: TNat::Value = Self::N> {
                FZero<K: TNat::Value> => FZero<TNat::Succ<K>>,
                FSucc<I: TFin::Value> => FSucc<Weaken<I>>,
            }
        }

        /// Runtime reification of a bounded index: its numeric index and the
        /// bound it was built under.
        pub trait Reify {
            /// The index's value.
            const INDEX: usize;
            /// The exclusive upper bound of the index.
            const BOUND: usize;
        }

        impl<K: TNat::Value + TNat::Reify> Reify for FZero<K> {
            const INDEX: usize = 0;
            const BOUND: usize = K::VALUE + 1;
        }

        impl<I: TFin::Value + Reify> Reify for FSucc<I> {
            const INDEX: usize = I::INDEX + 1;
            const BOUND: usize = I::BOUND + 1;
        }

        /// Reifies `I` as its numeric index at compile time.
        pub const fn to_usize<I: TFin::Expr>() -> usize
        where
            Eval<I>: Reify,
        {
            <Eval<I> as Reify>::INDEX
        }

        /// Reifies `I` as its exclusive upper bound at compile time.
        pub const fn bound<I: TFin::Value>() -> usize
        where
            Eval<I>: Reify,
        {
            <Eval<I> as Reify>::BOUND
        }
    }
}
