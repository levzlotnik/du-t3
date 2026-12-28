//! 4-bit nibble arithmetic (`TNibble`) and 1-bit full adder/subtractor
//! primitives backing the fixed-width unsigned doubling tower.

use du_t3_core::prelude::*;

use crate::std::{TBool, TOrdering};

du_t3_macros::program! {
    use TBool::{And, EqBool, Not, Or, Xor} is zfn;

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

    /// Result of a 4-bit * 4-bit product: `16 * Hi + Lo`.
    zstruct TMulNibble {
        type Hi: TNibble::Value;
        type Lo: TNibble::Value;
    }

    impl zenum TNibble {
        /// Literal helper for 4-bit nibbles (`0..=15`, `0x0..=0xF`, `0o0..=0o17`, `0b0..=0b1111`).
        pub macro_rules! lit {
            ($n:literal) => {
                $crate::builtin_uint_lit!(
                    4,
                    $n,
                    $crate::std::TNibble::Data,
                    $crate::std::TBool::False,
                    $crate::std::TBool::True
                )
            };
        }

        /// 1-bit full adder: `A + B + CarryIn = 2 * Carry + Sum`.
        zfn AddBit<A: TBool::Value, B: TBool::Value, CarryIn: TBool::Value>: TBitSum::Value {
            match A {
                TBool::True => match B {
                    TBool::True => TBitSum::Value { type Carry = TBool::True; type Sum = CarryIn; },
                    TBool::False => match CarryIn {
                        TBool::True => TBitSum::Value { type Carry = TBool::True; type Sum = TBool::False; },
                        TBool::False => TBitSum::Value { type Carry = TBool::False; type Sum = TBool::True; },
                    },
                },
                TBool::False => match B {
                    TBool::True => match CarryIn {
                        TBool::True => TBitSum::Value { type Carry = TBool::True; type Sum = TBool::False; },
                        TBool::False => TBitSum::Value { type Carry = TBool::False; type Sum = TBool::True; },
                    },
                    TBool::False => TBitSum::Value { type Carry = TBool::False; type Sum = CarryIn; },
                },
            }
        }

        /// 1-bit full subtractor: `A - B - BorrowIn = Diff - 2 * Borrow`.
        zfn SubBit<A: TBool::Value, B: TBool::Value, BorrowIn: TBool::Value>: TBitDiff::Value {
            match A {
                TBool::True => match B {
                    TBool::True => TBitDiff::Value { type Borrow = BorrowIn; type Diff = BorrowIn; },
                    TBool::False => TBitDiff::Value { type Borrow = TBool::False; type Diff = Not<BorrowIn>; },
                },
                TBool::False => match B {
                    TBool::True => TBitDiff::Value { type Borrow = TBool::True; type Diff = Not<BorrowIn>; },
                    TBool::False => TBitDiff::Value { type Borrow = BorrowIn; type Diff = BorrowIn; },
                },
            }
        }

        /// 1-bit unsigned comparison (`False < True`).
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

        /// Conditional select between two nibbles.
        zfn Sel<Cond: TBool::Value, OnTrue: TNibble::Value, OnFalse: TNibble::Value>: TNibble::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// Nibble equality.
        zfn Eq<A: TNibble::Value, B: TNibble::Value>: TBool::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> =>
                        And<And<EqBool<A0, B0>, EqBool<A1, B1>>, And<EqBool<A2, B2>, EqBool<A3, B3>>>,
                },
            }
        }

        /// Bitwise AND of two nibbles.
        zfn BitAnd<A: TNibble::Value, B: TNibble::Value>: TNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> =>
                        TNibble::Data<And<A0, B0>, And<A1, B1>, And<A2, B2>, And<A3, B3>>,
                },
            }
        }

        /// Bitwise OR of two nibbles.
        zfn BitOr<A: TNibble::Value, B: TNibble::Value>: TNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> =>
                        TNibble::Data<Or<A0, B0>, Or<A1, B1>, Or<A2, B2>, Or<A3, B3>>,
                },
            }
        }

        /// Bitwise XOR of two nibbles.
        zfn BitXor<A: TNibble::Value, B: TNibble::Value>: TNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> =>
                        TNibble::Data<Xor<A0, B0>, Xor<A1, B1>, Xor<A2, B2>, Xor<A3, B3>>,
                },
            }
        }

        /// Bitwise NOT of a nibble.
        zfn BitNot<A: TNibble::Value>: TNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> =>
                    TNibble::Data<Not<A0>, Not<A1>, Not<A2>, Not<A3>>,
            }
        }

        /// Add two nibbles with carry-in: `A + B + CarryIn = 16 * Carry + Nibble`.
        zfn Add<A: TNibble::Value, B: TNibble::Value, CarryIn: TBool::Value>: TAddNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> => {
                        let S0: TBitSum::Value = TNibble::AddBit<A0, B0, CarryIn>;
                        let S1: TBitSum::Value = TNibble::AddBit<A1, B1, TBitSum::Carry<S0>>;
                        let S2: TBitSum::Value = TNibble::AddBit<A2, B2, TBitSum::Carry<S1>>;
                        let S3: TBitSum::Value = TNibble::AddBit<A3, B3, TBitSum::Carry<S2>>;
                        TAddNibble::Value {
                            type Carry = TBitSum::Carry<S3>;
                            type Nibble = TNibble::Data<
                                TBitSum::Sum<S0>,
                                TBitSum::Sum<S1>,
                                TBitSum::Sum<S2>,
                                TBitSum::Sum<S3>,
                            >;
                        }
                    },
                },
            }
        }

        /// Subtract two nibbles with borrow-in: `A - B - BorrowIn = Nibble - 16 * Borrow`.
        zfn Sub<A: TNibble::Value, B: TNibble::Value, BorrowIn: TBool::Value>: TSubNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> => {
                        let D0: TBitDiff::Value = TNibble::SubBit<A0, B0, BorrowIn>;
                        let D1: TBitDiff::Value = TNibble::SubBit<A1, B1, TBitDiff::Borrow<D0>>;
                        let D2: TBitDiff::Value = TNibble::SubBit<A2, B2, TBitDiff::Borrow<D1>>;
                        let D3: TBitDiff::Value = TNibble::SubBit<A3, B3, TBitDiff::Borrow<D2>>;
                        TSubNibble::Value {
                            type Borrow = TBitDiff::Borrow<D3>;
                            type Nibble = TNibble::Data<
                                TBitDiff::Diff<D0>,
                                TBitDiff::Diff<D1>,
                                TBitDiff::Diff<D2>,
                                TBitDiff::Diff<D3>,
                            >;
                        }
                    },
                },
            }
        }

        /// Compare two 4-bit nibbles.
        zfn Cmp<A: TNibble::Value, B: TNibble::Value>: TOrdering::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> => {
                        match TNibble::CmpBit<A3, B3> as TOrdering::Value {
                            TOrdering::Less => TOrdering::Less,
                            TOrdering::Greater => TOrdering::Greater,
                            TOrdering::Equal => match TNibble::CmpBit<A2, B2> as TOrdering::Value {
                                TOrdering::Less => TOrdering::Less,
                                TOrdering::Greater => TOrdering::Greater,
                                TOrdering::Equal => match TNibble::CmpBit<A1, B1> as TOrdering::Value {
                                    TOrdering::Less => TOrdering::Less,
                                    TOrdering::Greater => TOrdering::Greater,
                                    TOrdering::Equal => TNibble::CmpBit<A0, B0>,
                                },
                            },
                        }
                    },
                },
            }
        }

        /// Multiply two 4-bit nibbles: `A * B = 16 * Hi + Lo`.
        zfn Mul<A: TNibble::Value, B: TNibble::Value>: TMulNibble::Value {
            match A {
                TNibble::Data<A0: TBool::Value, A1: TBool::Value, A2: TBool::Value, A3: TBool::Value> => match B {
                    TNibble::Data<B0: TBool::Value, B1: TBool::Value, B2: TBool::Value, B3: TBool::Value> => {
                        let P00: TBool::Value = And<A0, B0>;
                        let P10: TBool::Value = And<A1, B0>;
                        let P20: TBool::Value = And<A2, B0>;
                        let P30: TBool::Value = And<A3, B0>;

                        let P01: TBool::Value = And<A0, B1>;
                        let P11: TBool::Value = And<A1, B1>;
                        let P21: TBool::Value = And<A2, B1>;
                        let P31: TBool::Value = And<A3, B1>;

                        let P02: TBool::Value = And<A0, B2>;
                        let P12: TBool::Value = And<A1, B2>;
                        let P22: TBool::Value = And<A2, B2>;
                        let P32: TBool::Value = And<A3, B2>;

                        let P03: TBool::Value = And<A0, B3>;
                        let P13: TBool::Value = And<A1, B3>;
                        let P23: TBool::Value = And<A2, B3>;
                        let P33: TBool::Value = And<A3, B3>;

                        let R1_1: TBitSum::Value = TNibble::AddBit<P10, P01, TBool::False>;
                        let R1_2: TBitSum::Value = TNibble::AddBit<P20, P11, TBitSum::Carry<R1_1>>;
                        let R1_3: TBitSum::Value = TNibble::AddBit<P30, P21, TBitSum::Carry<R1_2>>;
                        let R1_4: TBitSum::Value = TNibble::AddBit<TBool::False, P31, TBitSum::Carry<R1_3>>;

                        let R2_2: TBitSum::Value = TNibble::AddBit<TBitSum::Sum<R1_2>, P02, TBool::False>;
                        let R2_3: TBitSum::Value = TNibble::AddBit<TBitSum::Sum<R1_3>, P12, TBitSum::Carry<R2_2>>;
                        let R2_4: TBitSum::Value = TNibble::AddBit<TBitSum::Sum<R1_4>, P22, TBitSum::Carry<R2_3>>;
                        let R2_5: TBitSum::Value = TNibble::AddBit<TBitSum::Carry<R1_4>, P32, TBitSum::Carry<R2_4>>;

                        let R3_3: TBitSum::Value = TNibble::AddBit<TBitSum::Sum<R2_3>, P03, TBool::False>;
                        let R3_4: TBitSum::Value = TNibble::AddBit<TBitSum::Sum<R2_4>, P13, TBitSum::Carry<R3_3>>;
                        let R3_5: TBitSum::Value = TNibble::AddBit<TBitSum::Sum<R2_5>, P23, TBitSum::Carry<R3_4>>;
                        let R3_6: TBitSum::Value = TNibble::AddBit<TBitSum::Carry<R2_5>, P33, TBitSum::Carry<R3_5>>;

                        TMulNibble::Value {
                            type Lo = TNibble::Data<
                                P00,
                                TBitSum::Sum<R1_1>,
                                TBitSum::Sum<R2_2>,
                                TBitSum::Sum<R3_3>,
                            >;
                            type Hi = TNibble::Data<
                                TBitSum::Sum<R3_4>,
                                TBitSum::Sum<R3_5>,
                                TBitSum::Sum<R3_6>,
                                TBitSum::Carry<R3_6>,
                            >;
                        }
                    },
                },
            }
        }
    }
}

/// Zero nibble (`0x0`).
pub type NibbleZero = TNibble::Data<TBool::False, TBool::False, TBool::False, TBool::False>;
