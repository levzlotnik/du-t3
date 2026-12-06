//! `TNat`: Peano natural numbers with literals, arithmetic, and comparisons.

use du_t3_core::prelude::*;

use super::{TBool, TOrdering};

du_t3_macros::program! {
    /// Peano natural numbers.
    zenum TNat {
        Zero,
        Succ<N: TNat::AsTrait>,
    }

    impl TNat {
        /// Peano literal: `TNat::lit!(4)` is `Succ<Succ<Succ<Succ<Zero>>>>`.
        /// Every path is `$crate`-relative, so the macro works from any crate
        /// without `TNat` in scope.
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::__du_t3_builtins::builtin_nat_lit!($n, $crate::TNat::Zero, $crate::TNat::Succ)
            };
        }

        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: TNat::AsTrait>: TNat::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => M,
                Succ<K: TNat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }

        /// Multiplication with the receiver as the left operand.
        zfn Mul<Self, M: TNat::AsTrait>: TNat::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::AsTrait> => TNat::Add::Call<M, Mul::Call<K, M>>,
            }
        }

        /// Saturating subtraction with the receiver as the left operand:
        /// `Sub(Succ(a), Zero) = Succ(a)`, `Sub(Succ(a), Succ(b)) = Sub(a, b)`,
        /// and `Sub(Zero, _) = Zero`.
        zfn Sub<Self, M: TNat::AsTrait>: TNat::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::AsTrait> => match M {
                    Zero => Succ<K>,
                    Succ<J: TNat::AsTrait> => Sub::Call<K, J>,
                },
            }
        }

        /// The predecessor of the receiver: `Pred(Zero) = Zero`.
        zfn Pred<Self>: TNat::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::AsTrait> => K,
            }
        }

        /// The comparison of the receiver (left) with `M` (right).
        zfn Cmp<Self, M: TNat::AsTrait>: TOrdering::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => match M {
                    Zero => TOrdering::Equal,
                    Succ<J: TNat::AsTrait> => TOrdering::Less,
                },
                Succ<K: TNat::AsTrait> => match M {
                    Zero => TOrdering::Greater,
                    Succ<J: TNat::AsTrait> => Cmp::Call<K, J>,
                },
            }
        }

        /// Whether the receiver equals `M`.
        zfn EqNat<Self, M: TNat::AsTrait>: TBool::AsTrait {
            TOrdering::IsEqual::Call<TNat::Cmp::Call<Self, M>>
        }

        /// Whether the receiver is strictly less than `M`.
        zfn Lt<Self, M: TNat::AsTrait>: TBool::AsTrait {
            TOrdering::IsLess::Call<TNat::Cmp::Call<Self, M>>
        }

        /// Whether the receiver is at most `M` (not greater than `M`).
        zfn Le<Self, M: TNat::AsTrait>: TBool::AsTrait {
            TBool::Not::Call<TOrdering::IsGreater::Call<TNat::Cmp::Call<Self, M>>>
        }

        /// The minimum of the receiver and `M`.
        zfn Min<Self, M: TNat::AsTrait>: TNat::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::AsTrait> => match M {
                    Zero => Zero,
                    Succ<J: TNat::AsTrait> => Succ<Min::Call<K, J>>,
                },
            }
        }

        /// The maximum of the receiver and `M`.
        zfn Max<Self, M: TNat::AsTrait>: TNat::AsTrait {
            use TNat::intro::*;
            match Self {
                Zero => M,
                Succ<K: TNat::AsTrait> => match M {
                    Zero => Succ<K>,
                    Succ<J: TNat::AsTrait> => Succ<Max::Call<K, J>>,
                },
            }
        }

        /// Runtime reification of a Peano numeral as a `usize`.
        pub trait Reify {
            /// The numeral's value.
            const VALUE: usize;
        }

        impl Reify for Zero {
            const VALUE: usize = 0;
        }

        impl<P: TNat::AsTrait + Reify> Reify for Succ<P> {
            const VALUE: usize = P::VALUE + 1;
        }

        /// Reifies `N` as a `usize` at compile time.
        pub const fn to_usize<N: Reify>() -> usize {
            N::VALUE
        }
    }
}
