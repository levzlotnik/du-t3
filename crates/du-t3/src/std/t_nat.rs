//! `TNat`: Peano natural numbers with literals, arithmetic, and comparisons.

use du_t3_core::prelude::*;

use super::{TBool, TOrdering};

du_t3_macros::program! {
    use TBool::Not is zfn;
    use TOrdering::{IsEqual, IsGreater, IsLess} is zfn;

    /// Peano natural numbers.
    zenum TNat {
        Zero,
        Succ<N: TNat::Value>,
    }

    impl zenum TNat {
        /// Peano literal: `TNat::lit!(4)` is `Succ<Succ<Succ<Succ<Zero>>>>`.
        /// Every path is `$crate`-relative, so the macro works from any crate
        /// without `TNat` in scope.
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::builtin_nat_lit!($n, $crate::std::TNat::Zero, $crate::std::TNat::Succ)
            };
        }

        /// Addition with the receiver as the left operand.
        zfn Add<Self, M: TNat::Value>: TNat::Value {
            use TNat::intro::*;
            match Self {
                Zero => M,
                Succ<K: TNat::Value> => Succ<Add<K, M>>,
            }
        }

        /// Multiplication with the receiver as the left operand.
        zfn Mul<Self, M: TNat::Value>: TNat::Value {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::Value> => TNat::Add<M, Mul<K, M>>,
            }
        }

        /// Saturating subtraction with the receiver as the left operand:
        /// `Sub(Succ(a), Zero) = Succ(a)`, `Sub(Succ(a), Succ(b)) = Sub(a, b)`,
        /// and `Sub(Zero, _) = Zero`.
        zfn Sub<Self, M: TNat::Value>: TNat::Value {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::Value> => match M {
                    Zero => Succ<K>,
                    Succ<J: TNat::Value> => Sub<K, J>,
                },
            }
        }

        /// The predecessor of the receiver: `Pred(Zero) = Zero`.
        zfn Pred<Self>: TNat::Value {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::Value> => K,
            }
        }

        /// The comparison of the receiver (left) with `M` (right).
        zfn Cmp<Self, M: TNat::Value>: TOrdering::Value {
            use TNat::intro::*;
            match Self {
                Zero => match M {
                    Zero => TOrdering::Equal,
                    Succ<J: TNat::Value> => TOrdering::Less,
                },
                Succ<K: TNat::Value> => match M {
                    Zero => TOrdering::Greater,
                    Succ<J: TNat::Value> => Cmp<K, J>,
                },
            }
        }

        /// Whether the receiver equals `M`.
        zfn EqNat<Self, M: TNat::Value>: TBool::Value {
            TOrdering::IsEqual<TNat::Cmp<Self, M>>
        }

        /// Whether the receiver is strictly less than `M`.
        zfn Lt<Self, M: TNat::Value>: TBool::Value {
            TOrdering::IsLess<TNat::Cmp<Self, M>>
        }

        /// Whether the receiver is at most `M` (not greater than `M`).
        zfn Le<Self, M: TNat::Value>: TBool::Value {
            TBool::Not<TOrdering::IsGreater<TNat::Cmp<Self, M>>>
        }

        /// The minimum of the receiver and `M`.
        zfn Min<Self, M: TNat::Value>: TNat::Value {
            use TNat::intro::*;
            match Self {
                Zero => Zero,
                Succ<K: TNat::Value> => match M {
                    Zero => Zero,
                    Succ<J: TNat::Value> => Succ<Min<K, J>>,
                },
            }
        }

        /// The maximum of the receiver and `M`.
        zfn Max<Self, M: TNat::Value>: TNat::Value {
            use TNat::intro::*;
            match Self {
                Zero => M,
                Succ<K: TNat::Value> => match M {
                    Zero => Succ<K>,
                    Succ<J: TNat::Value> => Succ<Max<K, J>>,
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

        impl<P: TNat::Value + Reify> Reify for Succ<P> {
            const VALUE: usize = P::VALUE + 1;
        }

        /// Reifies `N` as a `usize` at compile time.
        pub const fn to_usize<N: TNat::Expr>() -> usize
        where
            Eval<N>: Reify,
        {
            <Eval<N> as Reify>::VALUE
        }
    }
}
