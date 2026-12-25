//! Canonical Coq-style arbitrary-precision binary integers (`TPosBin`,
//! `TNNBin`, `TBin`) wired to `builtin_nn_bin_lit!` and `builtin_bin_lit!`.

use du_t3_core::prelude::*;

use crate::std::TOrdering;
use crate::std::t_uint::Reify;

du_t3_macros::program! {
    /// Strictly positive binary integer, LSB outermost:
    /// `One = 1`, `X0<P> = 2*P`, `X1<P> = 2*P + 1`.
    zenum TPosBin {
        One,
        X0<P: TPosBin::Value>,
        X1<P: TPosBin::Value>,
    }

    /// Non-negative arbitrary-precision binary integer (`0` or `Pos<P>`).
    zenum TNNBin {
        Zero,
        Pos<P: TPosBin::Value>,
    }

    /// Signed arbitrary-precision binary integer (`Zero`, `Pos<P>`, `Neg<P>`).
    zenum TBin {
        Zero,
        Pos<P: TPosBin::Value>,
        Neg<P: TPosBin::Value>,
    }

    impl zenum TPosBin {
        /// Successor (`P + 1`).
        zfn Succ<Self>: TPosBin::Value {
            use TPosBin::intro::*;
            match Self {
                One => X0<One>,
                X0<P: TPosBin::Value> => X1<P>,
                X1<P: TPosBin::Value> => X0<Succ<P>>,
            }
        }

        /// Add two positive binary integers (`A + B`).
        zfn Add<Self, Other: TPosBin::Value>: TPosBin::Value {
            use TPosBin::intro::*;
            match Self {
                One => TPosBin::Succ<Other>,
                X0<A: TPosBin::Value> => match Other {
                    One => X1<A>,
                    X0<B: TPosBin::Value> => X0<Add<A, B>>,
                    X1<B: TPosBin::Value> => X1<Add<A, B>>,
                },
                X1<A: TPosBin::Value> => match Other {
                    One => X0<TPosBin::Succ<A>>,
                    X0<B: TPosBin::Value> => X1<Add<A, B>>,
                    X1<B: TPosBin::Value> => X0<TPosBin::AddCarry<A, B>>,
                },
            }
        }

        /// Add two positive binary integers plus carry 1 (`A + B + 1`).
        zfn AddCarry<Self, Other: TPosBin::Value>: TPosBin::Value {
            use TPosBin::intro::*;
            match Self {
                One => TPosBin::Succ<TPosBin::Succ<Other>>,
                X0<A: TPosBin::Value> => match Other {
                    One => X0<TPosBin::Succ<A>>,
                    X0<B: TPosBin::Value> => X1<TPosBin::Add<A, B>>,
                    X1<B: TPosBin::Value> => X0<AddCarry<A, B>>,
                },
                X1<A: TPosBin::Value> => match Other {
                    One => X1<TPosBin::Succ<A>>,
                    X0<B: TPosBin::Value> => X0<AddCarry<A, B>>,
                    X1<B: TPosBin::Value> => X1<AddCarry<A, B>>,
                },
            }
        }

        /// Multiply two positive binary integers (`A * B`).
        zfn Mul<Self, Other: TPosBin::Value>: TPosBin::Value {
            use TPosBin::intro::*;
            match Self {
                One => Other,
                X0<A: TPosBin::Value> => X0<Mul<A, Other>>,
                X1<A: TPosBin::Value> => TPosBin::Add<Other, X0<Mul<A, Other>>>,
            }
        }

        /// Compare two positive binary integers using a continuation `Cont`
        /// carrying the comparison of lower bits seen so far.
        zfn CmpCont<Self, Other: TPosBin::Value, Cont: TOrdering::Value>: TOrdering::Value {
            use TPosBin::intro::*;
            match Self {
                One => match Other {
                    One => Cont,
                    X0<B: TPosBin::Value> => TOrdering::Less,
                    X1<B: TPosBin::Value> => TOrdering::Less,
                },
                X0<A: TPosBin::Value> => match Other {
                    One => TOrdering::Greater,
                    X0<B: TPosBin::Value> => CmpCont<A, B, Cont>,
                    X1<B: TPosBin::Value> => CmpCont<A, B, TOrdering::Less>,
                },
                X1<A: TPosBin::Value> => match Other {
                    One => TOrdering::Greater,
                    X0<B: TPosBin::Value> => CmpCont<A, B, TOrdering::Greater>,
                    X1<B: TPosBin::Value> => CmpCont<A, B, Cont>,
                },
            }
        }

        /// Compare two positive binary integers.
        zfn Cmp<Self, Other: TPosBin::Value>: TOrdering::Value {
            TPosBin::CmpCont<Self, Other, TOrdering::Equal>
        }

        /// Double a `TBin` value (`2 * X`).
        zfn DoubleZ<X: TBin::Value>: TBin::Value {
            match X {
                TBin::Zero => TBin::Zero,
                TBin::Pos<P: TPosBin::Value> => TBin::Pos<TPosBin::X0<P>>,
                TBin::Neg<P: TPosBin::Value> => TBin::Neg<TPosBin::X0<P>>,
            }
        }

        /// `2 * X + 1` on `TBin`.
        zfn SuccDoubleZ<X: TBin::Value>: TBin::Value {
            match X {
                TBin::Zero => TBin::Pos<TPosBin::One>,
                TBin::Pos<P: TPosBin::Value> => TBin::Pos<TPosBin::X1<P>>,
                TBin::Neg<P: TPosBin::Value> => TBin::Neg<TPosBin::PredDouble<P>>,
            }
        }

        /// `2 * X - 1` on `TBin`.
        zfn PredDoubleZ<X: TBin::Value>: TBin::Value {
            match X {
                TBin::Zero => TBin::Neg<TPosBin::One>,
                TBin::Pos<P: TPosBin::Value> => TBin::Pos<TPosBin::PredDouble<P>>,
                TBin::Neg<P: TPosBin::Value> => TBin::Neg<TPosBin::X1<P>>,
            }
        }

        /// `2 * P - 1` on `TPosBin` (always positive since `P >= 1`).
        zfn PredDouble<Self>: TPosBin::Value {
            use TPosBin::intro::*;
            match Self {
                One => One,
                X0<P: TPosBin::Value> => X1<PredDouble<P>>,
                X1<P: TPosBin::Value> => X1<X0<P>>,
            }
        }

        /// Exact signed difference `A - B` returning `TBin`.
        zfn Sub<Self, Other: TPosBin::Value>: TBin::Value {
            use TPosBin::intro::*;
            match Self {
                One => match Other {
                    One => TBin::Zero,
                    X0<B: TPosBin::Value> => TBin::Neg<TPosBin::PredDouble<B>>,
                    X1<B: TPosBin::Value> => TBin::Neg<X0<B>>,
                },
                X0<A: TPosBin::Value> => match Other {
                    One => TBin::Pos<TPosBin::PredDouble<A>>,
                    X0<B: TPosBin::Value> => TPosBin::DoubleZ<Sub<A, B>>,
                    X1<B: TPosBin::Value> => TPosBin::PredDoubleZ<Sub<A, B>>,
                },
                X1<A: TPosBin::Value> => match Other {
                    One => TBin::Pos<X0<A>>,
                    X0<B: TPosBin::Value> => TPosBin::SuccDoubleZ<Sub<A, B>>,
                    X1<B: TPosBin::Value> => TPosBin::DoubleZ<Sub<A, B>>,
                },
            }
        }
    }

    impl zenum TNNBin {
        /// Non-negative binary literal (`TNNBin::lit!(42)`, `TNNBin::lit!(0xCAFE)`).
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::builtin_nn_bin_lit!(
                    $n,
                    $crate::std::TNNBin::Zero,
                    $crate::std::TNNBin::Pos,
                    $crate::std::TPosBin::One,
                    $crate::std::TPosBin::X0,
                    $crate::std::TPosBin::X1
                )
            };
        }

        /// Successor (`N + 1`).
        zfn Succ<Self>: TNNBin::Value {
            use TNNBin::intro::*;
            match Self {
                Zero => Pos<TPosBin::One>,
                Pos<P: TPosBin::Value> => Pos<TPosBin::Succ<P>>,
            }
        }

        /// Addition (`A + B`).
        zfn Add<Self, Other: TNNBin::Value>: TNNBin::Value {
            use TNNBin::intro::*;
            match Self {
                Zero => Other,
                Pos<A: TPosBin::Value> => match Other {
                    Zero => Pos<A>,
                    Pos<B: TPosBin::Value> => Pos<TPosBin::Add<A, B>>,
                },
            }
        }

        /// Multiplication (`A * B`).
        zfn Mul<Self, Other: TNNBin::Value>: TNNBin::Value {
            use TNNBin::intro::*;
            match Self {
                Zero => Zero,
                Pos<A: TPosBin::Value> => match Other {
                    Zero => Zero,
                    Pos<B: TPosBin::Value> => Pos<TPosBin::Mul<A, B>>,
                },
            }
        }

        /// Comparison.
        zfn Cmp<Self, Other: TNNBin::Value>: TOrdering::Value {
            use TNNBin::intro::*;
            match Self {
                Zero => match Other {
                    Zero => TOrdering::Equal,
                    Pos<B: TPosBin::Value> => TOrdering::Less,
                },
                Pos<A: TPosBin::Value> => match Other {
                    Zero => TOrdering::Greater,
                    Pos<B: TPosBin::Value> => TPosBin::Cmp<A, B>,
                },
            }
        }

        /// Reify any evaluating `TNNBin` (up to `u128::MAX`) into a `const u128`.
        pub const fn to_u128<X: TNNBin::Expr>() -> u128
        where
            Eval<X>: Reify<u128>,
        {
            <Eval<X> as Reify<u128>>::VALUE
        }
    }

    impl zenum TBin {
        /// Signed binary literal (`TBin::lit!(-42)`, `TBin::lit!(0xDEAD)`).
        pub macro_rules! lit {
            ($($lit:tt)+) => {
                $crate::builtin_bin_lit!(
                    $($lit)+,
                    $crate::std::TBin::Zero,
                    $crate::std::TBin::Pos,
                    $crate::std::TBin::Neg,
                    $crate::std::TPosBin::One,
                    $crate::std::TPosBin::X0,
                    $crate::std::TPosBin::X1
                )
            };
        }

        /// Unary negation (`-X`).
        zfn Negate<Self>: TBin::Value {
            use TBin::intro::*;
            match Self {
                Zero => Zero,
                Pos<P: TPosBin::Value> => Neg<P>,
                Neg<P: TPosBin::Value> => Pos<P>,
            }
        }

        /// Absolute value (`|X| -> TNNBin`).
        zfn Abs<Self>: TNNBin::Value {
            use TBin::intro::*;
            match Self {
                Zero => TNNBin::Zero,
                Pos<P: TPosBin::Value> => TNNBin::Pos<P>,
                Neg<P: TPosBin::Value> => TNNBin::Pos<P>,
            }
        }

        /// Signed addition (`A + B`).
        zfn Add<Self, Other: TBin::Value>: TBin::Value {
            use TBin::intro::*;
            match Self {
                Zero => Other,
                Pos<A: TPosBin::Value> => match Other {
                    Zero => Pos<A>,
                    Pos<B: TPosBin::Value> => Pos<TPosBin::Add<A, B>>,
                    Neg<B: TPosBin::Value> => TPosBin::Sub<A, B>,
                },
                Neg<A: TPosBin::Value> => match Other {
                    Zero => Neg<A>,
                    Pos<B: TPosBin::Value> => TPosBin::Sub<B, A>,
                    Neg<B: TPosBin::Value> => Neg<TPosBin::Add<A, B>>,
                },
            }
        }

        /// Signed subtraction (`A - B`).
        zfn Sub<Self, Other: TBin::Value>: TBin::Value {
            TBin::Add<Self, TBin::Negate<Other>>
        }

        /// Signed multiplication (`A * B`).
        zfn Mul<Self, Other: TBin::Value>: TBin::Value {
            use TBin::intro::*;
            match Self {
                Zero => Zero,
                Pos<A: TPosBin::Value> => match Other {
                    Zero => Zero,
                    Pos<B: TPosBin::Value> => Pos<TPosBin::Mul<A, B>>,
                    Neg<B: TPosBin::Value> => Neg<TPosBin::Mul<A, B>>,
                },
                Neg<A: TPosBin::Value> => match Other {
                    Zero => Zero,
                    Pos<B: TPosBin::Value> => Neg<TPosBin::Mul<A, B>>,
                    Neg<B: TPosBin::Value> => Pos<TPosBin::Mul<A, B>>,
                },
            }
        }

        /// Signed comparison.
        zfn Cmp<Self, Other: TBin::Value>: TOrdering::Value {
            use TBin::intro::*;
            match Self {
                Zero => match Other {
                    Zero => TOrdering::Equal,
                    Pos<B: TPosBin::Value> => TOrdering::Less,
                    Neg<B: TPosBin::Value> => TOrdering::Greater,
                },
                Pos<A: TPosBin::Value> => match Other {
                    Zero => TOrdering::Greater,
                    Pos<B: TPosBin::Value> => TPosBin::Cmp<A, B>,
                    Neg<B: TPosBin::Value> => TOrdering::Greater,
                },
                Neg<A: TPosBin::Value> => match Other {
                    Zero => TOrdering::Less,
                    Pos<B: TPosBin::Value> => TOrdering::Less,
                    Neg<B: TPosBin::Value> => TPosBin::Cmp<B, A>,
                },
            }
        }

        /// Reify any evaluating `TBin` (within `i128` range) into a `const i128`.
        pub const fn to_i128<X: TBin::Expr>() -> i128
        where
            Eval<X>: Reify<i128>,
        {
            <Eval<X> as Reify<i128>>::VALUE
        }
    }
}

impl Reify<u128> for TPosBin::One {
    const VALUE: u128 = 1;
}

impl<P: TPosBin::Value + Reify<u128>> Reify<u128> for TPosBin::X0<P> {
    const VALUE: u128 = P::VALUE << 1;
}

impl<P: TPosBin::Value + Reify<u128>> Reify<u128> for TPosBin::X1<P> {
    const VALUE: u128 = (P::VALUE << 1) | 1;
}

impl Reify<u128> for TNNBin::Zero {
    const VALUE: u128 = 0;
}

impl<P: TPosBin::Value + Reify<u128>> Reify<u128> for TNNBin::Pos<P> {
    const VALUE: u128 = P::VALUE;
}

impl Reify<i128> for TBin::Zero {
    const VALUE: i128 = 0;
}

impl<P: TPosBin::Value + Reify<u128>> Reify<i128> for TBin::Pos<P> {
    const VALUE: i128 = P::VALUE as i128;
}

impl<P: TPosBin::Value + Reify<u128>> Reify<i128> for TBin::Neg<P> {
    const VALUE: i128 = (P::VALUE as i128).wrapping_neg();
}
