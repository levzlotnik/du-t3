//! `Nat`: Peano natural numbers with literals, arithmetic, and comparisons.

use du_t3_core::prelude::*;

use super::{Bool, Ordering};

du_t3_macros::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    impl Nat {
        /// Peano literal: `Nat::lit!(4)` is `Succ<Succ<Succ<Succ<Zero>>>>`.
        /// Every path is `$crate`-relative, so the macro works from any crate
        /// without `Nat` in scope.
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::__du_t3_builtins::builtin_nat_lit!($n, $crate::Nat::Zero, $crate::Nat::Succ)
            };
        }

        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }

        /// Multiplication with the receiver as the left operand.
        zfn Mul<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: Nat::AsTrait> => Nat::Add::Call<M, Mul::Call<K, M>>,
            }
        }

        /// Saturating subtraction with the receiver as the left operand:
        /// `Sub(Succ(a), Zero) = Succ(a)`, `Sub(Succ(a), Succ(b)) = Sub(a, b)`,
        /// and `Sub(Zero, _) = Zero`.
        zfn Sub<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: Nat::AsTrait> => match M {
                    Zero => Succ<K>,
                    Succ<J: Nat::AsTrait> => Sub::Call<K, J>,
                },
            }
        }

        /// The predecessor of the receiver: `Pred(Zero) = Zero`.
        zfn Pred<Self>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: Nat::AsTrait> => K,
            }
        }

        /// The comparison of the receiver (left) with `M` (right).
        zfn Cmp<Self, M: Nat::AsTrait>: Ordering::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => match M {
                    Zero => Ordering::Equal,
                    Succ<J: Nat::AsTrait> => Ordering::Less,
                },
                Succ<K: Nat::AsTrait> => match M {
                    Zero => Ordering::Greater,
                    Succ<J: Nat::AsTrait> => Cmp::Call<K, J>,
                },
            }
        }

        /// Whether the receiver equals `M`.
        zfn EqNat<Self, M: Nat::AsTrait>: Bool::AsTrait {
            Ordering::IsEqual::Call<Nat::Cmp::Call<Self, M>>
        }

        /// Whether the receiver is strictly less than `M`.
        zfn Lt<Self, M: Nat::AsTrait>: Bool::AsTrait {
            Ordering::IsLess::Call<Nat::Cmp::Call<Self, M>>
        }

        /// Whether the receiver is at most `M` (not greater than `M`).
        zfn Le<Self, M: Nat::AsTrait>: Bool::AsTrait {
            Bool::Not::Call<Ordering::IsGreater::Call<Nat::Cmp::Call<Self, M>>>
        }

        /// The minimum of the receiver and `M`.
        zfn Min<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: Nat::AsTrait> => match M {
                    Zero => Zero,
                    Succ<J: Nat::AsTrait> => Succ<Min::Call<K, J>>,
                },
            }
        }

        /// The maximum of the receiver and `M`.
        zfn Max<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => match M {
                    Zero => Succ<K>,
                    Succ<J: Nat::AsTrait> => Succ<Max::Call<K, J>>,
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

        impl<P: Nat::AsTrait + Reify> Reify for Succ<P> {
            const VALUE: usize = P::VALUE + 1;
        }

        /// Reifies `N` as a `usize` at compile time.
        pub const fn to_usize<N: Reify>() -> usize {
            N::VALUE
        }
    }
}
