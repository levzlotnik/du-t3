//! The 37-`let` `MulAddBits` diamond DAG stress test in ONE grouped
//! `ComputeBlock` (collapsed to 10 topological-frontier `_Let_d` supertraits)
//! under the MLTT + NbE ABI.

du_t3::setup!();
use du_t3::std::TBool;
use crate::common::assert_defeq;

/// Single-bit literal helper (`1` = `True`, `0` = `False`).
macro_rules! tbit {
    (0) => {
        ::du_t3::std::TBool::False
    };
    (1) => {
        ::du_t3::std::TBool::True
    };
}

/// 4-bit LSB-first nibble literal: value = `b0 + 2*b1 + 4*b2 + 8*b3`.
macro_rules! tnibble {
    ($b0:tt, $b1:tt, $b2:tt, $b3:tt) => {
        TNibble::Data<tbit!($b0), tbit!($b1), tbit!($b2), tbit!($b3)>
    };
}

du_t3::program! {
    use zfn TBool::{And, Not, Or};

    /// A 4-bit nibble, LSB-first: value = `B0 + 2*B1 + 4*B2 + 8*B3`.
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

    /// Result of adding two nibbles with carry-in: `16 * Carry + Nibble`.
    zstruct TAddNibble {
        type Carry: TBool::Value;
        type Nibble: TNibble::Value;
    }

    /// Result of a nibble multiply-accumulate: `16 * Msb + Lsb`.
    zstruct TMulNibble {
        type Msb: TNibble::Value;
        type Lsb: TNibble::Value;
    }

    impl TNibble {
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

        /// Add two nibbles with carry-in: `A + B + CarryIn = 16 * Carry + Nibble`.
        zfn Add<
            A: TNibble::Value,
            B: TNibble::Value,
            CarryIn: TBool::Value,
        >: TAddNibble::Value {
            match A {
                TNibble::Data<
                    A0: TBool::Value,
                    A1: TBool::Value,
                    A2: TBool::Value,
                    A3: TBool::Value,
                > => match B {
                    TNibble::Data<
                        B0: TBool::Value,
                        B1: TBool::Value,
                        B2: TBool::Value,
                        B3: TBool::Value,
                    > => {
                        let S0: TBitSum::Value = TNibble::AddBit<A0, B0, CarryIn>;
                        let C0: TBool::Value = TBitSum::Carry<S0>;
                        let Sum0: TBool::Value = TBitSum::Sum<S0>;
                        let S1: TBitSum::Value = TNibble::AddBit<A1, B1, C0>;
                        let C1: TBool::Value = TBitSum::Carry<S1>;
                        let Sum1: TBool::Value = TBitSum::Sum<S1>;
                        let S2: TBitSum::Value = TNibble::AddBit<A2, B2, C1>;
                        let C2: TBool::Value = TBitSum::Carry<S2>;
                        let Sum2: TBool::Value = TBitSum::Sum<S2>;
                        let S3: TBitSum::Value = TNibble::AddBit<A3, B3, C2>;
                        TAddNibble::Value {
                            type Carry = TBitSum::Carry<S3>;
                            type Nibble = TNibble::Data<
                                Sum0,
                                Sum1,
                                Sum2,
                                TBitSum::Sum<S3>,
                            >;
                        }
                    }
                },
            }
        }

        /// Shift a nibble left by one bit, inserting `Bit` at the LSB.
        zfn Shl1WithBit<Self, Bit: TBool::Value>: TAddNibble::Value {
            match Self {
                TNibble::Data<
                    B0: TBool::Value,
                    B1: TBool::Value,
                    B2: TBool::Value,
                    B3: TBool::Value,
                > => TAddNibble::Value {
                    type Carry = B3;
                    type Nibble = TNibble::Data<Bit, B0, B1, B2>;
                },
            }
        }

        /// Bitwise AND of two nibbles.
        zfn BitAnd<A: TNibble::Value, B: TNibble::Value>: TNibble::Value {
            match A {
                TNibble::Data<
                    A0: TBool::Value,
                    A1: TBool::Value,
                    A2: TBool::Value,
                    A3: TBool::Value,
                > => match B {
                    TNibble::Data<
                        B0: TBool::Value,
                        B1: TBool::Value,
                        B2: TBool::Value,
                        B3: TBool::Value,
                    > => TNibble::Data<
                        TBool::And<A0, B0>,
                        TBool::And<A1, B1>,
                        TBool::And<A2, B2>,
                        TBool::And<A3, B3>,
                    >,
                },
            }
        }

        /// Full 37-`let` diamond DAG multiply-accumulate in ONE grouped `ComputeBlock`:
        /// `16 * Msb + Lsb = (8*A3 + 4*A2 + 2*A1 + A0) * B + Acc + CarryIn`.
        zfn MulAddBits<
            A0: TBool::Value,
            A1: TBool::Value,
            A2: TBool::Value,
            A3: TBool::Value,
            B: TNibble::Value,
            Acc: TNibble::Value,
            CarryIn: TBool::Value,
        >: TMulNibble::Value {
            let Zero: TNibble::Value = tnibble!(0, 0, 0, 0);
            let S3: TNibble::Value =
                TNibble::BitAnd<B, TNibble::Data<A3, A3, A3, A3>>;
            let S2: TNibble::Value =
                TNibble::BitAnd<B, TNibble::Data<A2, A2, A2, A2>>;
            let S1: TNibble::Value =
                TNibble::BitAnd<B, TNibble::Data<A1, A1, A1, A1>>;
            let S0: TNibble::Value =
                TNibble::BitAnd<B, TNibble::Data<A0, A0, A0, A0>>;
            let H0: TNibble::Value = tnibble!(0, 0, 0, 0);
            let L0: TNibble::Value = tnibble!(0, 0, 0, 0);
            let SH1: TAddNibble::Value = TNibble::Shl1WithBit<L0, TBool::False>;
            let LS1: TNibble::Value = TAddNibble::Nibble<SH1>;
            let D1: TAddNibble::Value = TNibble::Add<LS1, S3, TBool::False>;
            let DH1: TAddNibble::Value =
                TNibble::Add<H0, H0, TAddNibble::Carry<SH1>>;
            let CH1: TAddNibble::Value =
                TNibble::Add<TAddNibble::Nibble<DH1>, Zero, TAddNibble::Carry<D1>>;
            let L1: TNibble::Value = TAddNibble::Nibble<D1>;
            let H1: TNibble::Value = TAddNibble::Nibble<CH1>;
            let SH2: TAddNibble::Value = TNibble::Shl1WithBit<L1, TBool::False>;
            let LS2: TNibble::Value = TAddNibble::Nibble<SH2>;
            let D2: TAddNibble::Value = TNibble::Add<LS2, S2, TBool::False>;
            let DH2: TAddNibble::Value =
                TNibble::Add<H1, H1, TAddNibble::Carry<SH2>>;
            let CH2: TAddNibble::Value =
                TNibble::Add<TAddNibble::Nibble<DH2>, Zero, TAddNibble::Carry<D2>>;
            let L2: TNibble::Value = TAddNibble::Nibble<D2>;
            let H2: TNibble::Value = TAddNibble::Nibble<CH2>;
            let SH3: TAddNibble::Value = TNibble::Shl1WithBit<L2, TBool::False>;
            let LS3: TNibble::Value = TAddNibble::Nibble<SH3>;
            let D3: TAddNibble::Value = TNibble::Add<LS3, S1, TBool::False>;
            let DH3: TAddNibble::Value =
                TNibble::Add<H2, H2, TAddNibble::Carry<SH3>>;
            let CH3: TAddNibble::Value =
                TNibble::Add<TAddNibble::Nibble<DH3>, Zero, TAddNibble::Carry<D3>>;
            let L3: TNibble::Value = TAddNibble::Nibble<D3>;
            let H3: TNibble::Value = TAddNibble::Nibble<CH3>;
            let SH4: TAddNibble::Value = TNibble::Shl1WithBit<L3, TBool::False>;
            let LS4: TNibble::Value = TAddNibble::Nibble<SH4>;
            let D4: TAddNibble::Value = TNibble::Add<LS4, S0, TBool::False>;
            let DH4: TAddNibble::Value =
                TNibble::Add<H3, H3, TAddNibble::Carry<SH4>>;
            let CH4: TAddNibble::Value =
                TNibble::Add<TAddNibble::Nibble<DH4>, Zero, TAddNibble::Carry<D4>>;
            let L4: TNibble::Value = TAddNibble::Nibble<D4>;
            let H4: TNibble::Value = TAddNibble::Nibble<CH4>;
            let Tf: TAddNibble::Value = TNibble::Add<L4, Acc, CarryIn>;
            let Uf: TAddNibble::Value =
                TNibble::Add<H4, Zero, TAddNibble::Carry<Tf>>;
            TMulNibble::Value {
                type Msb = TAddNibble::Nibble<Uf>;
                type Lsb = TAddNibble::Nibble<Tf>;
            }
        }
    }
}

#[test]
fn mul_add_bits_37_let_diamond_dag() {
    /// `13 * 11 + 9 + 1 = 153 = 9 * 16 + 9` (`Msb = 9 = 1001`, `Lsb = 9 = 1001`).
    type Res153 = TNibble::MulAddBits<
        TBool::True,
        TBool::False,
        TBool::True,
        TBool::True,
        tnibble!(1, 1, 0, 1),
        tnibble!(1, 0, 0, 1),
        TBool::True,
    >;
    assert_defeq::<TMulNibble::Msb<Res153>, tnibble!(1, 0, 0, 1)>();
    assert_defeq::<TMulNibble::Lsb<Res153>, tnibble!(1, 0, 0, 1)>();

    /// `15 * 15 + 15 + 1 = 241 = 15 * 16 + 1` (`Msb = 15 = 1111`, `Lsb = 1 = 1000` LSB-first).
    type Res241 = TNibble::MulAddBits<
        TBool::True,
        TBool::True,
        TBool::True,
        TBool::True,
        tnibble!(1, 1, 1, 1),
        tnibble!(1, 1, 1, 1),
        TBool::True,
    >;
    assert_defeq::<TMulNibble::Msb<Res241>, tnibble!(1, 1, 1, 1)>();
    assert_defeq::<TMulNibble::Lsb<Res241>, tnibble!(1, 0, 0, 0)>();
}
