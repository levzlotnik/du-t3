//! Positional arbitrary-precision radix domains — octal (`TNNOct`/`TOct`),
//! decimal (`TNNDec`/`TDec`), and hexadecimal (`TNNHex`/`THex`) — wired to
//! `builtin_{nn_,}{oct,dec,hex}_lit!` with compile-time `Reify` support.

use du_t3_core::prelude::*;

use crate::std::t_uint::Reify;

du_t3_macros::program! {
    /// Non-zero octal leading digit (`1..=7`).
    zenum TOctNz { O1, O2, O3, O4, O5, O6, O7 }

    /// Octal digit (`0..=7`).
    zenum TOctDigit { O0, O1, O2, O3, O4, O5, O6, O7 }

    /// Positive octal integer, LSB outermost.
    zenum TPosOct {
        Lead<D: TOctNz::Value>,
        Step<D: TOctDigit::Value, High: TPosOct::Value>,
    }

    /// Non-negative arbitrary-precision octal integer.
    zenum TNNOct {
        Zero,
        Pos<P: TPosOct::Value>,
    }

    /// Signed arbitrary-precision octal integer.
    zenum TOct {
        Zero,
        Pos<P: TPosOct::Value>,
        Neg<P: TPosOct::Value>,
    }

    impl zenum TNNOct {
        /// Non-negative octal literal (`TNNOct::lit!(0o755)`).
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::builtin_nn_oct_lit!(
                    $n,
                    $crate::std::TNNOct::Zero,
                    $crate::std::TNNOct::Pos,
                    $crate::std::TPosOct::Lead,
                    $crate::std::TPosOct::Step,
                    $crate::std::TOctNz,
                    $crate::std::TOctDigit
                )
            };
        }

        /// Reify any evaluating `TNNOct` (up to `u128::MAX`) into a `const u128`.
        pub const fn to_u128<X: TNNOct::Expr>() -> u128
        where
            Eval<X>: Reify<u128>,
        {
            <Eval<X> as Reify<u128>>::VALUE
        }
    }

    impl zenum TOct {
        /// Signed octal literal (`TOct::lit!(-0o755)`).
        pub macro_rules! lit {
            ($($lit:tt)+) => {
                $crate::builtin_oct_lit!(
                    $($lit)+,
                    $crate::std::TOct::Zero,
                    $crate::std::TOct::Pos,
                    $crate::std::TOct::Neg,
                    $crate::std::TPosOct::Lead,
                    $crate::std::TPosOct::Step,
                    $crate::std::TOctNz,
                    $crate::std::TOctDigit
                )
            };
        }

        /// Unary negation.
        zfn Negate<Self>: TOct::Value {
            use TOct::intro::*;
            match Self {
                Zero => Zero,
                Pos<P: TPosOct::Value> => Neg<P>,
                Neg<P: TPosOct::Value> => Pos<P>,
            }
        }

        /// Reify any evaluating `TOct` (within `i128` range) into a `const i128`.
        pub const fn to_i128<X: TOct::Expr>() -> i128
        where
            Eval<X>: Reify<i128>,
        {
            <Eval<X> as Reify<i128>>::VALUE
        }
    }

    /// Non-zero decimal leading digit (`1..=9`).
    zenum TDecNz { D1, D2, D3, D4, D5, D6, D7, D8, D9 }

    /// Decimal digit (`0..=9`).
    zenum TDecDigit { D0, D1, D2, D3, D4, D5, D6, D7, D8, D9 }

    /// Positive decimal integer, LSB outermost.
    zenum TPosDec {
        Lead<D: TDecNz::Value>,
        Step<D: TDecDigit::Value, High: TPosDec::Value>,
    }

    /// Non-negative arbitrary-precision decimal integer.
    zenum TNNDec {
        Zero,
        Pos<P: TPosDec::Value>,
    }

    /// Signed arbitrary-precision decimal integer.
    zenum TDec {
        Zero,
        Pos<P: TPosDec::Value>,
        Neg<P: TPosDec::Value>,
    }

    impl zenum TNNDec {
        /// Non-negative decimal literal (`TNNDec::lit!(12345)`).
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::builtin_nn_dec_lit!(
                    $n,
                    $crate::std::TNNDec::Zero,
                    $crate::std::TNNDec::Pos,
                    $crate::std::TPosDec::Lead,
                    $crate::std::TPosDec::Step,
                    $crate::std::TDecNz,
                    $crate::std::TDecDigit
                )
            };
        }

        /// Reify any evaluating `TNNDec` (up to `u128::MAX`) into a `const u128`.
        pub const fn to_u128<X: TNNDec::Expr>() -> u128
        where
            Eval<X>: Reify<u128>,
        {
            <Eval<X> as Reify<u128>>::VALUE
        }
    }

    impl zenum TDec {
        /// Signed decimal literal (`TDec::lit!(-12345)`).
        pub macro_rules! lit {
            ($($lit:tt)+) => {
                $crate::builtin_dec_lit!(
                    $($lit)+,
                    $crate::std::TDec::Zero,
                    $crate::std::TDec::Pos,
                    $crate::std::TDec::Neg,
                    $crate::std::TPosDec::Lead,
                    $crate::std::TPosDec::Step,
                    $crate::std::TDecNz,
                    $crate::std::TDecDigit
                )
            };
        }

        /// Unary negation.
        zfn Negate<Self>: TDec::Value {
            use TDec::intro::*;
            match Self {
                Zero => Zero,
                Pos<P: TPosDec::Value> => Neg<P>,
                Neg<P: TPosDec::Value> => Pos<P>,
            }
        }

        /// Reify any evaluating `TDec` (within `i128` range) into a `const i128`.
        pub const fn to_i128<X: TDec::Expr>() -> i128
        where
            Eval<X>: Reify<i128>,
        {
            <Eval<X> as Reify<i128>>::VALUE
        }
    }

    /// Non-zero hexadecimal leading digit (`1..=F`).
    zenum THexNz { X1, X2, X3, X4, X5, X6, X7, X8, X9, XA, XB, XC, XD, XE, XF }

    /// Hexadecimal digit (`0..=F`).
    zenum THexDigit { X0, X1, X2, X3, X4, X5, X6, X7, X8, X9, XA, XB, XC, XD, XE, XF }

    /// Positive hexadecimal integer, LSB outermost.
    zenum TPosHex {
        Lead<D: THexNz::Value>,
        Step<D: THexDigit::Value, High: TPosHex::Value>,
    }

    /// Non-negative arbitrary-precision hexadecimal integer.
    zenum TNNHex {
        Zero,
        Pos<P: TPosHex::Value>,
    }

    /// Signed arbitrary-precision hexadecimal integer.
    zenum THex {
        Zero,
        Pos<P: TPosHex::Value>,
        Neg<P: TPosHex::Value>,
    }

    impl zenum TNNHex {
        /// Non-negative hexadecimal literal (`TNNHex::lit!(0xDEAD_BEEF)`).
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::builtin_nn_hex_lit!(
                    $n,
                    $crate::std::TNNHex::Zero,
                    $crate::std::TNNHex::Pos,
                    $crate::std::TPosHex::Lead,
                    $crate::std::TPosHex::Step,
                    $crate::std::THexNz,
                    $crate::std::THexDigit
                )
            };
        }

        /// Reify any evaluating `TNNHex` (up to `u128::MAX`) into a `const u128`.
        pub const fn to_u128<X: TNNHex::Expr>() -> u128
        where
            Eval<X>: Reify<u128>,
        {
            <Eval<X> as Reify<u128>>::VALUE
        }
    }

    impl zenum THex {
        /// Signed hexadecimal literal (`THex::lit!(-0xFF)`).
        pub macro_rules! lit {
            ($($lit:tt)+) => {
                $crate::builtin_hex_lit!(
                    $($lit)+,
                    $crate::std::THex::Zero,
                    $crate::std::THex::Pos,
                    $crate::std::THex::Neg,
                    $crate::std::TPosHex::Lead,
                    $crate::std::TPosHex::Step,
                    $crate::std::THexNz,
                    $crate::std::THexDigit
                )
            };
        }

        /// Unary negation.
        zfn Negate<Self>: THex::Value {
            use THex::intro::*;
            match Self {
                Zero => Zero,
                Pos<P: TPosHex::Value> => Neg<P>,
                Neg<P: TPosHex::Value> => Pos<P>,
            }
        }

        /// Reify any evaluating `THex` (within `i128` range) into a `const i128`.
        pub const fn to_i128<X: THex::Expr>() -> i128
        where
            Eval<X>: Reify<i128>,
        {
            <Eval<X> as Reify<i128>>::VALUE
        }
    }
}

macro_rules! impl_digit_reify {
    ($Mod:ident => $($Ctor:ident = $val:literal),* $(,)?) => {
        $(
            impl Reify<u8> for $Mod::$Ctor {
                const VALUE: u8 = $val;
            }
        )*
    };
}

macro_rules! impl_pos_radix_reify {
    ($Base:literal, $Nz:ident, $Digit:ident, $Pos:ident, $NN:ident, $Signed:ident) => {
        impl<D: $Nz::Value + Reify<u8>> Reify<u128> for $Pos::Lead<D> {
            const VALUE: u128 = D::VALUE as u128;
        }

        impl<D: $Digit::Value + Reify<u8>, High: $Pos::Value + Reify<u128>> Reify<u128>
            for $Pos::Step<D, High>
        {
            const VALUE: u128 = High::VALUE * ($Base as u128) + (D::VALUE as u128);
        }

        impl Reify<u128> for $NN::Zero {
            const VALUE: u128 = 0;
        }

        impl<P: $Pos::Value + Reify<u128>> Reify<u128> for $NN::Pos<P> {
            const VALUE: u128 = P::VALUE;
        }

        impl Reify<i128> for $Signed::Zero {
            const VALUE: i128 = 0;
        }

        impl<P: $Pos::Value + Reify<u128>> Reify<i128> for $Signed::Pos<P> {
            const VALUE: i128 = P::VALUE as i128;
        }

        impl<P: $Pos::Value + Reify<u128>> Reify<i128> for $Signed::Neg<P> {
            const VALUE: i128 = (P::VALUE as i128).wrapping_neg();
        }
    };
}

impl_digit_reify!(TOctNz => O1 = 1, O2 = 2, O3 = 3, O4 = 4, O5 = 5, O6 = 6, O7 = 7);
impl_digit_reify!(TOctDigit => O0 = 0, O1 = 1, O2 = 2, O3 = 3, O4 = 4, O5 = 5, O6 = 6, O7 = 7);
impl_pos_radix_reify!(8, TOctNz, TOctDigit, TPosOct, TNNOct, TOct);

impl_digit_reify!(TDecNz => D1 = 1, D2 = 2, D3 = 3, D4 = 4, D5 = 5, D6 = 6, D7 = 7, D8 = 8, D9 = 9);
impl_digit_reify!(TDecDigit => D0 = 0, D1 = 1, D2 = 2, D3 = 3, D4 = 4, D5 = 5, D6 = 6, D7 = 7, D8 = 8, D9 = 9);
impl_pos_radix_reify!(10, TDecNz, TDecDigit, TPosDec, TNNDec, TDec);

impl_digit_reify!(THexNz =>
    X1 = 1, X2 = 2, X3 = 3, X4 = 4, X5 = 5, X6 = 6, X7 = 7, X8 = 8,
    X9 = 9, XA = 10, XB = 11, XC = 12, XD = 13, XE = 14, XF = 15,
);
impl_digit_reify!(THexDigit =>
    X0 = 0, X1 = 1, X2 = 2, X3 = 3, X4 = 4, X5 = 5, X6 = 6, X7 = 7,
    X8 = 8, X9 = 9, XA = 10, XB = 11, XC = 12, XD = 13, XE = 14, XF = 15,
);
impl_pos_radix_reify!(16, THexNz, THexDigit, TPosHex, TNNHex, THex);
