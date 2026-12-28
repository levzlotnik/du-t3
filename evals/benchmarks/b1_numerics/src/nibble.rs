//! 4-bit nibble arithmetic (`TNibble`) under `du-t3`'s MLTT + NbE ABI.
//!
//! LSB-first: `TNibble::Data<B0, B1, B2, B3>` represents `B0 + 2*B1 + 4*B2 + 8*B3`,
//! where `TBool::True = 1` and `TBool::False = 0`.

du_t3::setup!();

use du_t3::std::{TBool, TOrdering};

use crate::reify::{Reify, ReifyHex, hex_char};

du_t3::program! {
    use TBool::{And, Not, Or} is zfn;

    /// A 4-bit unsigned nibble, LSB-first: `B0 + 2*B1 + 4*B2 + 8*B3`.
    zenum TNibble {
        Data<
            B0: TBool::Value,
            B1: TBool::Value,
            B2: TBool::Value,
            B3: TBool::Value,
        >,
    }

    /// Result of a 1-bit full adder: `A + B + CarryIn = 2 * Carry + Sum`.
    zstruct TBitSum {
        type Carry: TBool::Value;
        type Sum: TBool::Value;
    }

    /// Result of a 1-bit full subtractor: `A - B - BorrowIn = Diff - 2 * Borrow`.
    zstruct TBitDiff {
        type Borrow: TBool::Value;
        type Diff: TBool::Value;
    }

    /// Result of adding two nibbles with carry-in: `16 * Carry + Nibble`.
    zstruct TAddNibble {
        type Carry: TBool::Value;
        type Nibble: TNibble::Value;
    }

    /// Result of subtracting two nibbles with borrow-in: `Nibble - 16 * Borrow`.
    zstruct TSubNibble {
        type Borrow: TBool::Value;
        type Nibble: TNibble::Value;
    }

    /// Result of a 4-bit × 4-bit product: `16 * Hi + Lo`.
    zstruct TMulNibble {
        type Hi: TNibble::Value;
        type Lo: TNibble::Value;
    }

    impl zenum TNibble {
        /// Literal helper for 4-bit nibbles (`0x0..=0xF` or `0..=15`).
        pub macro_rules! lit {
            (0) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::False> };
            (1) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::False> };
            (2) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::False> };
            (3) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::False> };
            (4) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False> };
            (5) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False> };
            (6) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False> };
            (7) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False> };
            (8) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::True> };
            (9) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::True> };
            (10) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::True> };
            (11) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::True> };
            (12) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True> };
            (13) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True> };
            (14) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::False, ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True> };
            (15) => { $crate::nibble::TNibble::Data<::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True,  ::du_t3::std::TBool::True> };
            (0x0) => { $crate::nibble::TNibble::lit!(0) };
            (0x1) => { $crate::nibble::TNibble::lit!(1) };
            (0x2) => { $crate::nibble::TNibble::lit!(2) };
            (0x3) => { $crate::nibble::TNibble::lit!(3) };
            (0x4) => { $crate::nibble::TNibble::lit!(4) };
            (0x5) => { $crate::nibble::TNibble::lit!(5) };
            (0x6) => { $crate::nibble::TNibble::lit!(6) };
            (0x7) => { $crate::nibble::TNibble::lit!(7) };
            (0x8) => { $crate::nibble::TNibble::lit!(8) };
            (0x9) => { $crate::nibble::TNibble::lit!(9) };
            (0xa) => { $crate::nibble::TNibble::lit!(10) };
            (0xb) => { $crate::nibble::TNibble::lit!(11) };
            (0xc) => { $crate::nibble::TNibble::lit!(12) };
            (0xd) => { $crate::nibble::TNibble::lit!(13) };
            (0xe) => { $crate::nibble::TNibble::lit!(14) };
            (0xf) => { $crate::nibble::TNibble::lit!(15) };
            (0xA) => { $crate::nibble::TNibble::lit!(10) };
            (0xB) => { $crate::nibble::TNibble::lit!(11) };
            (0xC) => { $crate::nibble::TNibble::lit!(12) };
            (0xD) => { $crate::nibble::TNibble::lit!(13) };
            (0xE) => { $crate::nibble::TNibble::lit!(14) };
            (0xF) => { $crate::nibble::TNibble::lit!(15) };
        }

        /// 1-bit full adder: `A + B + CarryIn = 2 * Carry + Sum`.
        zfn AddBit<
            A: TBool::Value,
            B: TBool::Value,
            CarryIn: TBool::Value,
        >: TBitSum::Value {
            match A {
                TBool::True => match B {
                    TBool::True => TBitSum::Value {
                        type Carry = TBool::True;
                        type Sum = CarryIn;
                    },
                    TBool::False => match CarryIn {
                        TBool::True => TBitSum::Value {
                            type Carry = TBool::True;
                            type Sum = TBool::False;
                        },
                        TBool::False => TBitSum::Value {
                            type Carry = TBool::False;
                            type Sum = TBool::True;
                        },
                    },
                },
                TBool::False => match B {
                    TBool::True => match CarryIn {
                        TBool::True => TBitSum::Value {
                            type Carry = TBool::True;
                            type Sum = TBool::False;
                        },
                        TBool::False => TBitSum::Value {
                            type Carry = TBool::False;
                            type Sum = TBool::True;
                        },
                    },
                    TBool::False => TBitSum::Value {
                        type Carry = TBool::False;
                        type Sum = CarryIn;
                    },
                },
            }
        }

        /// 1-bit full subtractor: `A - B - BorrowIn = Diff - 2 * Borrow`.
        zfn SubBit<
            A: TBool::Value,
            B: TBool::Value,
            BorrowIn: TBool::Value,
        >: TBitDiff::Value {
            match A {
                TBool::True => match B {
                    TBool::True => TBitDiff::Value {
                        type Borrow = BorrowIn;
                        type Diff = BorrowIn;
                    },
                    TBool::False => TBitDiff::Value {
                        type Borrow = TBool::False;
                        type Diff = TBool::Not<BorrowIn>;
                    },
                },
                TBool::False => match B {
                    TBool::True => TBitDiff::Value {
                        type Borrow = TBool::True;
                        type Diff = TBool::Not<BorrowIn>;
                    },
                    TBool::False => TBitDiff::Value {
                        type Borrow = BorrowIn;
                        type Diff = BorrowIn;
                    },
                },
            }
        }

        /// 1-bit comparison (`False < True`).
        zfn CmpBit<A: TBool::Value, B: TBool::Value>: TOrdering::Value {
            match A {
                TBool::True => match B {
                    TBool::True => TOrdering::Equal,
                    TBool::False => TOrdering::Greater,
                },
                TBool::False => match B {
                    TBool::True => TOrdering::Less,
                    TBool::False => TOrdering::Equal,
                },
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<
            Cond: TBool::Value,
            OnTrue: TNibble::Value,
            OnFalse: TNibble::Value,
        >: TNibble::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// Add two nibbles with carry-in: `A + B + CarryIn = 16 * Carry + Nibble`.
        zfn Add<
            A: TNibble::Value,
            B: TNibble::Value,
            CarryIn: TBool::Value,
        >: TAddNibble::Value {
            ?add_nibble
        }

        /// Subtract two nibbles with borrow-in: `A - B - BorrowIn = Nibble - 16 * Borrow`.
        zfn Sub<
            A: TNibble::Value,
            B: TNibble::Value,
            BorrowIn: TBool::Value,
        >: TSubNibble::Value {
            ?sub_nibble
        }

        /// Compare two 4-bit nibbles (`Less`, `Equal`, or `Greater`).
        zfn Cmp<A: TNibble::Value, B: TNibble::Value>: TOrdering::Value {
            ?cmp_nibble
        }

        /// Multiply two 4-bit nibbles: `A * B = 16 * Hi + Lo`.
        zfn Mul<A: TNibble::Value, B: TNibble::Value>: TMulNibble::Value {
            ?mul_nibble
        }
    }
}

/// Zero nibble (`0x0`).
pub type NibbleZero = TNibble::Data<TBool::False, TBool::False, TBool::False, TBool::False>;

impl<B0: Reify<bool>, B1: Reify<bool>, B2: Reify<bool>, B3: Reify<bool>> Reify<u8>
    for TNibble::Data<B0, B1, B2, B3>
{
    const VALUE: u8 = (B0::VALUE as u8)
        | ((B1::VALUE as u8) << 1)
        | ((B2::VALUE as u8) << 2)
        | ((B3::VALUE as u8) << 3);
}

impl<
    const MAX: usize,
    B0: Reify<bool>,
    B1: Reify<bool>,
    B2: Reify<bool>,
    B3: Reify<bool>,
> ReifyHex<MAX> for TNibble::Data<B0, B1, B2, B3>
{
    const HEX_BUF: ([u8; MAX], usize) = {
        let mut buf = [0u8; MAX];
        buf[0] = hex_char(<Self as Reify<u8>>::VALUE);
        (buf, 1)
    };
}
