//! Fixed-width unsigned integer doubling tower (`TUint8`..`TUint4096`).
//!
//! `TUint8` and `TUint16` use schoolbook multiplication, while `TUint32`
//! through `TUint2048` use 3-multiplication additive Karatsuba widening
//! multiplication (`TUint2048::Mul<A, B>: TUint4096::Value`), staying strictly
//! under `rustc`'s default `recursion_limit = 128`.

use du_t3_core::prelude::*;

use crate::std::{TBool, TOrdering};

use super::nibble::{
    NibbleZero, TAddNibble, TBitDiff, TBitSum, TMulNibble, TNibble, TSubNibble,
};

/// Generate the `TUint8`..`TUint4096` doubling tower inside one `program!` block.
macro_rules! define_uint_tower {
    (
        base($Ctor8:ident, $Ctor16:ident);
        $(
            level $Name:ident ($AddRes:ident, $SubRes:ident, $Ctor:ident)
            over $Half:ident ($HalfAdd:ident, $HalfSub:ident)
            -> $Double:ident
            lit($bits:literal => [$($LitData:ident, $LitPair:ident),+]);
        )*
        top $Top:ident ($TopAdd:ident, $TopSub:ident, $TopCtor:ident)
        over $TopHalf:ident ($TopHalfAdd:ident, $TopHalfSub:ident)
        lit($top_bits:literal => [$($TopLitData:ident, $TopLitPair:ident),+]);
    ) => {
        du_t3_macros::program! {
            use zenum TNibble;
            use zstruct TBitSum;
            use zstruct TBitDiff;
            use zstruct TAddNibble;
            use zstruct TSubNibble;
            use zstruct TMulNibble;
            use zfn TBool::And;
            use zfn TNibble::{
                Add as NibbleAdd,
                AddBit,
                Cmp as NibbleCmp,
                Mul as NibbleMul,
                Sub as NibbleSub,
                SubBit,
            };

            /// 8-bit unsigned integer (`16 * Hi + Lo`).
            zstruct TUint8 {
                type Hi: TNibble::Value;
                type Lo: TNibble::Value;
            }

            /// 8-bit addition result with carry-out.
            zstruct TAdd8 {
                type Carry: TBool::Value;
                type Val: TUint8::Value;
            }

            /// 8-bit subtraction result with borrow-out.
            zstruct TSub8 {
                type Borrow: TBool::Value;
                type Val: TUint8::Value;
            }

            /// 16-bit unsigned integer (`256 * Hi + Lo`).
            zstruct TUint16 {
                type Hi: TUint8::Value;
                type Lo: TUint8::Value;
            }

            /// 16-bit addition result with carry-out.
            zstruct TAdd16 {
                type Carry: TBool::Value;
                type Val: TUint16::Value;
            }

            /// 16-bit subtraction result with borrow-out.
            zstruct TSub16 {
                type Borrow: TBool::Value;
                type Val: TUint16::Value;
            }

            $(
                /// Fixed-width unsigned integer pair (`Hi`, `Lo`).
                zstruct $Name {
                    type Hi: $Half::Value;
                    type Lo: $Half::Value;
                }

                /// Fixed-width addition result with carry-out.
                zstruct $AddRes {
                    type Carry: TBool::Value;
                    type Val: $Name::Value;
                }

                /// Fixed-width subtraction result with borrow-out.
                zstruct $SubRes {
                    type Borrow: TBool::Value;
                    type Val: $Name::Value;
                }
            )*

            /// 4096-bit unsigned integer (`2^2048 * Hi + Lo`).
            zstruct $Top {
                type Hi: $TopHalf::Value;
                type Lo: $TopHalf::Value;
            }

            /// 4096-bit addition result with carry-out.
            zstruct $TopAdd {
                type Carry: TBool::Value;
                type Val: $Top::Value;
            }

            /// 4096-bit subtraction result with borrow-out.
            zstruct $TopSub {
                type Borrow: TBool::Value;
                type Val: $Top::Value;
            }

            /// Construct a `TUint8` from high and low `TNibble` halves.
            zfn $Ctor8<Hi: TNibble::Value, Lo: TNibble::Value>: TUint8::Value {
                TUint8::Value { type Hi = Hi; type Lo = Lo; }
            }

            /// Construct a `TUint16` from high and low `TUint8` halves.
            zfn $Ctor16<Hi: TUint8::Value, Lo: TUint8::Value>: TUint16::Value {
                TUint16::Value { type Hi = Hi; type Lo = Lo; }
            }

            /// Construct the top-level 4096-bit unsigned integer from 2048-bit halves.
            zfn $TopCtor<Hi: $TopHalf::Value, Lo: $TopHalf::Value>: $Top::Value {
                $Top::Value { type Hi = Hi; type Lo = Lo; }
            }

            impl zstruct TUint8 {
                /// Canonical zero-overhead pair witness for `TUint8::lit!`.
                pub struct Pair<Hi, Lo>(::core::marker::PhantomData<(Hi, Lo)>);

                impl<Hi: TNibble::Term, Lo: TNibble::Term> Interface for Pair<Hi, Lo> {
                    type Hi = Hi;
                    type Lo = Lo;
                }

                /// Canonical 8-bit unsigned literal (`TUint8::lit!(0xAB)` or `TUint8::lit!(255)`).
                pub macro_rules! lit {
                    ($n:literal) => {
                        $crate::builtin_uint_lit!(
                            8,
                            $n,
                            $crate::std::TNibble::Data,
                            $crate::std::TBool::False,
                            $crate::std::TBool::True,
                            $crate::std::TUint8::Data,
                            $crate::std::TUint8::Pair
                        )
                    };
                }

                /// Constant zero (`0x00`).
                zfn Zero<U: Unit::Value>: TUint8::Value {
                    TUint8::Value { type Hi = NibbleZero; type Lo = NibbleZero; }
                }

                /// Conditional select (`OnTrue` when `Cond` is `True`, else `OnFalse`).
                zfn Sel<Cond: TBool::Value, OnTrue: TUint8::Value, OnFalse: TUint8::Value>: TUint8::Value {
                    match Cond {
                        TBool::True => OnTrue,
                        TBool::False => OnFalse,
                    }
                }

                /// 8-bit addition with carry-in: `A + B + CarryIn = 256 * Carry + Val`.
                zfn AddWithCarry<A: TUint8::Value, B: TUint8::Value, CarryIn: TBool::Value>: TAdd8::Value {
                    let LoSum: TAddNibble::Value = NibbleAdd<TUint8::Lo<A>, TUint8::Lo<B>, CarryIn>;
                    let HiSum: TAddNibble::Value = NibbleAdd<TUint8::Hi<A>, TUint8::Hi<B>, TAddNibble::Carry<LoSum>>;
                    TAdd8::Value {
                        type Carry = TAddNibble::Carry<HiSum>;
                        type Val = TUint8::Value {
                            type Hi = TAddNibble::Nibble<HiSum>;
                            type Lo = TAddNibble::Nibble<LoSum>;
                        };
                    }
                }

                /// Wrapping 8-bit addition.
                zfn Add<A: TUint8::Value, B: TUint8::Value>: TUint8::Value {
                    TAdd8::Val<TUint8::AddWithCarry<A, B, TBool::False>>
                }

                /// 8-bit subtraction with borrow-in.
                zfn SubWithBorrow<A: TUint8::Value, B: TUint8::Value, BorrowIn: TBool::Value>: TSub8::Value {
                    let LoSub: TSubNibble::Value = NibbleSub<TUint8::Lo<A>, TUint8::Lo<B>, BorrowIn>;
                    let HiSub: TSubNibble::Value = NibbleSub<TUint8::Hi<A>, TUint8::Hi<B>, TSubNibble::Borrow<LoSub>>;
                    TSub8::Value {
                        type Borrow = TSubNibble::Borrow<HiSub>;
                        type Val = TUint8::Value {
                            type Hi = TSubNibble::Nibble<HiSub>;
                            type Lo = TSubNibble::Nibble<LoSub>;
                        };
                    }
                }

                /// Lexicographic unsigned comparison.
                zfn Cmp<A: TUint8::Value, B: TUint8::Value>: TOrdering::Value {
                    match NibbleCmp<TUint8::Hi<A>, TUint8::Hi<B>> as TOrdering::Value {
                        TOrdering::Less => TOrdering::Less,
                        TOrdering::Greater => TOrdering::Greater,
                        TOrdering::Equal => NibbleCmp<TUint8::Lo<A>, TUint8::Lo<B>>,
                    }
                }

                /// Widening 8-bit * 8-bit schoolbook multiplication -> `TUint16`.
                zfn Mul<A: TUint8::Value, B: TUint8::Value>: TUint16::Value {
                    let Pll: TMulNibble::Value = NibbleMul<TUint8::Lo<A>, TUint8::Lo<B>>;
                    let Plh: TMulNibble::Value = NibbleMul<TUint8::Lo<A>, TUint8::Hi<B>>;
                    let Phl: TMulNibble::Value = NibbleMul<TUint8::Hi<A>, TUint8::Lo<B>>;
                    let Phh: TMulNibble::Value = NibbleMul<TUint8::Hi<A>, TUint8::Hi<B>>;

                    let C1a: TAddNibble::Value = NibbleAdd<TMulNibble::Hi<Pll>, TMulNibble::Lo<Plh>, TBool::False>;
                    let C1b: TAddNibble::Value = NibbleAdd<TAddNibble::Nibble<C1a>, TMulNibble::Lo<Phl>, TBool::False>;

                    let C2a: TAddNibble::Value = NibbleAdd<TMulNibble::Lo<Phh>, TMulNibble::Hi<Plh>, TAddNibble::Carry<C1a>>;
                    let C2b: TAddNibble::Value = NibbleAdd<TAddNibble::Nibble<C2a>, TMulNibble::Hi<Phl>, TAddNibble::Carry<C1b>>;

                    let C3a: TAddNibble::Value = NibbleAdd<TMulNibble::Hi<Phh>, NibbleZero, TAddNibble::Carry<C2a>>;
                    let C3b: TAddNibble::Value = NibbleAdd<TAddNibble::Nibble<C3a>, NibbleZero, TAddNibble::Carry<C2b>>;

                    TUint16::Value {
                        type Hi = TUint8::Value {
                            type Hi = TAddNibble::Nibble<C3b>;
                            type Lo = TAddNibble::Nibble<C2b>;
                        };
                        type Lo = TUint8::Value {
                            type Hi = TAddNibble::Nibble<C1b>;
                            type Lo = TMulNibble::Lo<Pll>;
                        };
                    }
                }
            }

            impl zstruct TUint16 {
                /// Canonical zero-overhead pair witness for `TUint16::lit!`.
                pub struct Pair<Hi, Lo>(::core::marker::PhantomData<(Hi, Lo)>);

                impl<Hi: TUint8::Term, Lo: TUint8::Term> Interface for Pair<Hi, Lo> {
                    type Hi = Hi;
                    type Lo = Lo;
                }

                /// Canonical 16-bit unsigned literal (`TUint16::lit!(0xCAFE)`).
                pub macro_rules! lit {
                    ($n:literal) => {
                        $crate::builtin_uint_lit!(
                            16,
                            $n,
                            $crate::std::TNibble::Data,
                            $crate::std::TBool::False,
                            $crate::std::TBool::True,
                            $crate::std::TUint8::Data,
                            $crate::std::TUint8::Pair,
                            $crate::std::TUint16::Data,
                            $crate::std::TUint16::Pair
                        )
                    };
                }

                /// Constant zero (`0x0000`).
                zfn Zero<U: Unit::Value>: TUint16::Value {
                    TUint16::Value {
                        type Hi = TUint8::Zero<Unit::Tt>;
                        type Lo = TUint8::Zero<Unit::Tt>;
                    }
                }

                /// Conditional select.
                zfn Sel<Cond: TBool::Value, OnTrue: TUint16::Value, OnFalse: TUint16::Value>: TUint16::Value {
                    match Cond {
                        TBool::True => OnTrue,
                        TBool::False => OnFalse,
                    }
                }

                /// 16-bit addition with carry-in.
                zfn AddWithCarry<A: TUint16::Value, B: TUint16::Value, CarryIn: TBool::Value>: TAdd16::Value {
                    let LoSum: TAdd8::Value = TUint8::AddWithCarry<TUint16::Lo<A>, TUint16::Lo<B>, CarryIn>;
                    let HiSum: TAdd8::Value = TUint8::AddWithCarry<TUint16::Hi<A>, TUint16::Hi<B>, TAdd8::Carry<LoSum>>;
                    TAdd16::Value {
                        type Carry = TAdd8::Carry<HiSum>;
                        type Val = TUint16::Value {
                            type Hi = TAdd8::Val<HiSum>;
                            type Lo = TAdd8::Val<LoSum>;
                        };
                    }
                }

                /// Wrapping 16-bit addition.
                zfn Add<A: TUint16::Value, B: TUint16::Value>: TUint16::Value {
                    TAdd16::Val<TUint16::AddWithCarry<A, B, TBool::False>>
                }

                /// 16-bit subtraction with borrow-in.
                zfn SubWithBorrow<A: TUint16::Value, B: TUint16::Value, BorrowIn: TBool::Value>: TSub16::Value {
                    let LoSub: TSub8::Value = TUint8::SubWithBorrow<TUint16::Lo<A>, TUint16::Lo<B>, BorrowIn>;
                    let HiSub: TSub8::Value = TUint8::SubWithBorrow<TUint16::Hi<A>, TUint16::Hi<B>, TSub8::Borrow<LoSub>>;
                    TSub16::Value {
                        type Borrow = TSub8::Borrow<HiSub>;
                        type Val = TUint16::Value {
                            type Hi = TSub8::Val<HiSub>;
                            type Lo = TSub8::Val<LoSub>;
                        };
                    }
                }

                /// Lexicographic unsigned comparison.
                zfn Cmp<A: TUint16::Value, B: TUint16::Value>: TOrdering::Value {
                    match TUint8::Cmp<TUint16::Hi<A>, TUint16::Hi<B>> as TOrdering::Value {
                        TOrdering::Less => TOrdering::Less,
                        TOrdering::Greater => TOrdering::Greater,
                        TOrdering::Equal => TUint8::Cmp<TUint16::Lo<A>, TUint16::Lo<B>>,
                    }
                }

                /// Widening 16-bit * 16-bit schoolbook multiplication -> `TUint32`.
                zfn Mul<A: TUint16::Value, B: TUint16::Value>: TUint32::Value {
                    let Pll: TUint16::Value = TUint8::Mul<TUint16::Lo<A>, TUint16::Lo<B>>;
                    let Plh: TUint16::Value = TUint8::Mul<TUint16::Lo<A>, TUint16::Hi<B>>;
                    let Phl: TUint16::Value = TUint8::Mul<TUint16::Hi<A>, TUint16::Lo<B>>;
                    let Phh: TUint16::Value = TUint8::Mul<TUint16::Hi<A>, TUint16::Hi<B>>;
                    let Z8: TUint8::Value = TUint8::Zero<Unit::Tt>;

                    let C1a: TAdd8::Value = TUint8::AddWithCarry<TUint16::Hi<Pll>, TUint16::Lo<Plh>, TBool::False>;
                    let C1b: TAdd8::Value = TUint8::AddWithCarry<TAdd8::Val<C1a>, TUint16::Lo<Phl>, TBool::False>;

                    let C2a: TAdd8::Value = TUint8::AddWithCarry<TUint16::Lo<Phh>, TUint16::Hi<Plh>, TAdd8::Carry<C1a>>;
                    let C2b: TAdd8::Value = TUint8::AddWithCarry<TAdd8::Val<C2a>, TUint16::Hi<Phl>, TAdd8::Carry<C1b>>;

                    let C3a: TAdd8::Value = TUint8::AddWithCarry<TUint16::Hi<Phh>, Z8, TAdd8::Carry<C2a>>;
                    let C3b: TAdd8::Value = TUint8::AddWithCarry<TAdd8::Val<C3a>, Z8, TAdd8::Carry<C2b>>;

                    TUint32::Value {
                        type Hi = TUint16::Value {
                            type Hi = TAdd8::Val<C3b>;
                            type Lo = TAdd8::Val<C2b>;
                        };
                        type Lo = TUint16::Value {
                            type Hi = TAdd8::Val<C1b>;
                            type Lo = TUint16::Lo<Pll>;
                        };
                    }
                }
            }

            $(
                /// Construct this fixed-width unsigned integer from high and low halves.
                zfn $Ctor<Hi: $Half::Value, Lo: $Half::Value>: $Name::Value {
                    $Name::Value { type Hi = Hi; type Lo = Lo; }
                }

                impl zstruct $Name {
                    /// Canonical zero-overhead pair witness for `lit!`.
                    pub struct Pair<Hi, Lo>(::core::marker::PhantomData<(Hi, Lo)>);

                    impl<Hi: $Half::Term, Lo: $Half::Term> Interface for Pair<Hi, Lo> {
                        type Hi = Hi;
                        type Lo = Lo;
                    }

                    /// Canonical unsigned integer literal (decimal, `0x`, `0o`, or `0b`).
                    pub macro_rules! lit {
                        ($n:literal) => {
                            $crate::builtin_uint_lit!(
                                $bits,
                                $n,
                                $crate::std::TNibble::Data,
                                $crate::std::TBool::False,
                                $crate::std::TBool::True
                                $(, $crate::std::$LitData::Data, $crate::std::$LitPair::Pair)+
                            )
                        };
                    }

                    /// Constant zero.
                    zfn Zero<U: Unit::Value>: $Name::Value {
                        $Name::Value {
                            type Hi = $Half::Zero<Unit::Tt>;
                            type Lo = $Half::Zero<Unit::Tt>;
                        }
                    }

                    /// Conditional select.
                    zfn Sel<Cond: TBool::Value, OnTrue: $Name::Value, OnFalse: $Name::Value>: $Name::Value {
                        match Cond {
                            TBool::True => OnTrue,
                            TBool::False => OnFalse,
                        }
                    }

                    /// Addition with carry-in.
                    zfn AddWithCarry<A: $Name::Value, B: $Name::Value, CarryIn: TBool::Value>: $AddRes::Value {
                        let LoSum: $HalfAdd::Value = $Half::AddWithCarry<$Name::Lo<A>, $Name::Lo<B>, CarryIn>;
                        let HiSum: $HalfAdd::Value = $Half::AddWithCarry<$Name::Hi<A>, $Name::Hi<B>, $HalfAdd::Carry<LoSum>>;
                        $AddRes::Value {
                            type Carry = $HalfAdd::Carry<HiSum>;
                            type Val = $Name::Value {
                                type Hi = $HalfAdd::Val<HiSum>;
                                type Lo = $HalfAdd::Val<LoSum>;
                            };
                        }
                    }

                    /// Wrapping addition.
                    zfn Add<A: $Name::Value, B: $Name::Value>: $Name::Value {
                        $AddRes::Val<$Name::AddWithCarry<A, B, TBool::False>>
                    }

                    /// Subtraction with borrow-in.
                    zfn SubWithBorrow<A: $Name::Value, B: $Name::Value, BorrowIn: TBool::Value>: $SubRes::Value {
                        let LoSub: $HalfSub::Value = $Half::SubWithBorrow<$Name::Lo<A>, $Name::Lo<B>, BorrowIn>;
                        let HiSub: $HalfSub::Value = $Half::SubWithBorrow<$Name::Hi<A>, $Name::Hi<B>, $HalfSub::Borrow<LoSub>>;
                        $SubRes::Value {
                            type Borrow = $HalfSub::Borrow<HiSub>;
                            type Val = $Name::Value {
                                type Hi = $HalfSub::Val<HiSub>;
                                type Lo = $HalfSub::Val<LoSub>;
                            };
                        }
                    }

                    /// Lexicographic unsigned comparison.
                    zfn Cmp<A: $Name::Value, B: $Name::Value>: TOrdering::Value {
                        match $Half::Cmp<$Name::Hi<A>, $Name::Hi<B>> as TOrdering::Value {
                            TOrdering::Less => TOrdering::Less,
                            TOrdering::Greater => TOrdering::Greater,
                            TOrdering::Equal => $Half::Cmp<$Name::Lo<A>, $Name::Lo<B>>,
                        }
                    }

                    /// Widening 3-multiplication additive Karatsuba multiplication.
                    zfn Mul<A: $Name::Value, B: $Name::Value>: $Double::Value {
                        let Z0: $Name::Value = $Half::Mul<$Name::Lo<A>, $Name::Lo<B>>;
                        let Z2: $Name::Value = $Half::Mul<$Name::Hi<A>, $Name::Hi<B>>;
                        let SA: $HalfAdd::Value = $Half::AddWithCarry<$Name::Hi<A>, $Name::Lo<A>, TBool::False>;
                        let SB: $HalfAdd::Value = $Half::AddWithCarry<$Name::Hi<B>, $Name::Lo<B>, TBool::False>;
                        let Pmid: $Name::Value = $Half::Mul<$HalfAdd::Val<SA>, $HalfAdd::Val<SB>>;
                        let ZHalf: $Half::Value = $Half::Zero<Unit::Tt>;
                        let TermA: $Half::Value = $Half::Sel<$HalfAdd::Carry<SA>, $HalfAdd::Val<SB>, ZHalf>;
                        let TermB: $Half::Value = $Half::Sel<$HalfAdd::Carry<SB>, $HalfAdd::Val<SA>, ZHalf>;
                        let M1: $HalfAdd::Value = $Half::AddWithCarry<$Name::Hi<Pmid>, TermA, TBool::False>;
                        let M2: $HalfAdd::Value = $Half::AddWithCarry<$HalfAdd::Val<M1>, TermB, TBool::False>;
                        let Top0: TBitSum::Value = AddBit<And<$HalfAdd::Carry<SA>, $HalfAdd::Carry<SB>>, $HalfAdd::Carry<M1>, $HalfAdd::Carry<M2>>;
                        let Pfull: $Name::Value = $Name::Value {
                            type Hi = $HalfAdd::Val<M2>;
                            type Lo = $Name::Lo<Pmid>;
                        };
                        let D1: $SubRes::Value = $Name::SubWithBorrow<Pfull, Z0, TBool::False>;
                        let T1Lo: TBitDiff::Value = SubBit<TBitSum::Sum<Top0>, $SubRes::Borrow<D1>, TBool::False>;
                        let D2: $SubRes::Value = $Name::SubWithBorrow<$SubRes::Val<D1>, Z2, TBool::False>;
                        let T2Lo: TBitDiff::Value = SubBit<TBitDiff::Diff<T1Lo>, $SubRes::Borrow<D2>, TBool::False>;
                        let Mid: $Name::Value = $SubRes::Val<D2>;
                        let R1: $HalfAdd::Value = $Half::AddWithCarry<$Name::Hi<Z0>, $Name::Lo<Mid>, TBool::False>;
                        let R2: $HalfAdd::Value = $Half::AddWithCarry<$Name::Lo<Z2>, $Name::Hi<Mid>, $HalfAdd::Carry<R1>>;
                        let R3a: $HalfAdd::Value = $Half::AddWithCarry<$Name::Hi<Z2>, ZHalf, TBitDiff::Diff<T2Lo>>;
                        let R3b: $HalfAdd::Value = $Half::AddWithCarry<$HalfAdd::Val<R3a>, ZHalf, $HalfAdd::Carry<R2>>;
                        $Double::Value {
                            type Hi = $Name::Value {
                                type Hi = $HalfAdd::Val<R3b>;
                                type Lo = $HalfAdd::Val<R2>;
                            };
                            type Lo = $Name::Value {
                                type Hi = $HalfAdd::Val<R1>;
                                type Lo = $Name::Lo<Z0>;
                            };
                        }
                    }
                }
            )*

            impl zstruct $Top {
                /// Canonical zero-overhead pair witness for `TUint4096::lit!`.
                pub struct Pair<Hi, Lo>(::core::marker::PhantomData<(Hi, Lo)>);

                impl<Hi: $TopHalf::Term, Lo: $TopHalf::Term> Interface for Pair<Hi, Lo> {
                    type Hi = Hi;
                    type Lo = Lo;
                }

                /// Canonical 4096-bit unsigned integer literal (decimal, `0x`, `0o`, or `0b`).
                pub macro_rules! lit {
                    ($n:literal) => {
                        $crate::builtin_uint_lit!(
                            $top_bits,
                            $n,
                            $crate::std::TNibble::Data,
                            $crate::std::TBool::False,
                            $crate::std::TBool::True
                            $(, $crate::std::$TopLitData::Data, $crate::std::$TopLitPair::Pair)+
                        )
                    };
                }

                /// Constant zero.
                zfn Zero<U: Unit::Value>: $Top::Value {
                    $Top::Value {
                        type Hi = $TopHalf::Zero<Unit::Tt>;
                        type Lo = $TopHalf::Zero<Unit::Tt>;
                    }
                }

                /// Conditional select.
                zfn Sel<Cond: TBool::Value, OnTrue: $Top::Value, OnFalse: $Top::Value>: $Top::Value {
                    match Cond {
                        TBool::True => OnTrue,
                        TBool::False => OnFalse,
                    }
                }

                /// 4096-bit addition with carry-in.
                zfn AddWithCarry<A: $Top::Value, B: $Top::Value, CarryIn: TBool::Value>: $TopAdd::Value {
                    let LoSum: $TopHalfAdd::Value = $TopHalf::AddWithCarry<$Top::Lo<A>, $Top::Lo<B>, CarryIn>;
                    let HiSum: $TopHalfAdd::Value = $TopHalf::AddWithCarry<$Top::Hi<A>, $Top::Hi<B>, $TopHalfAdd::Carry<LoSum>>;
                    $TopAdd::Value {
                        type Carry = $TopHalfAdd::Carry<HiSum>;
                        type Val = $Top::Value {
                            type Hi = $TopHalfAdd::Val<HiSum>;
                            type Lo = $TopHalfAdd::Val<LoSum>;
                        };
                    }
                }

                /// Wrapping 4096-bit addition.
                zfn Add<A: $Top::Value, B: $Top::Value>: $Top::Value {
                    $TopAdd::Val<$Top::AddWithCarry<A, B, TBool::False>>
                }

                /// 4096-bit subtraction with borrow-in.
                zfn SubWithBorrow<A: $Top::Value, B: $Top::Value, BorrowIn: TBool::Value>: $TopSub::Value {
                    let LoSub: $TopHalfSub::Value = $TopHalf::SubWithBorrow<$Top::Lo<A>, $Top::Lo<B>, BorrowIn>;
                    let HiSub: $TopHalfSub::Value = $TopHalf::SubWithBorrow<$Top::Hi<A>, $Top::Hi<B>, $TopHalfSub::Borrow<LoSub>>;
                    $TopSub::Value {
                        type Borrow = $TopHalfSub::Borrow<HiSub>;
                        type Val = $Top::Value {
                            type Hi = $TopHalfSub::Val<HiSub>;
                            type Lo = $TopHalfSub::Val<LoSub>;
                        };
                    }
                }

                /// Lexicographic 4096-bit unsigned comparison.
                zfn Cmp<A: $Top::Value, B: $Top::Value>: TOrdering::Value {
                    match $TopHalf::Cmp<$Top::Hi<A>, $Top::Hi<B>> as TOrdering::Value {
                        TOrdering::Less => TOrdering::Less,
                        TOrdering::Greater => TOrdering::Greater,
                        TOrdering::Equal => $TopHalf::Cmp<$Top::Lo<A>, $Top::Lo<B>>,
                    }
                }
            }
        }
    };
}

define_uint_tower! {
    base(U8, U16);
    level TUint32 (TAdd32, TSub32, U32) over TUint16 (TAdd16, TSub16) -> TUint64
        lit(32 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32]);
    level TUint64 (TAdd64, TSub64, U64) over TUint32 (TAdd32, TSub32) -> TUint128
        lit(64 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64]);
    level TUint128 (TAdd128, TSub128, U128) over TUint64 (TAdd64, TSub64) -> TUint256
        lit(128 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64, TUint128, TUint128]);
    level TUint256 (TAdd256, TSub256, U256) over TUint128 (TAdd128, TSub128) -> TUint512
        lit(256 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64, TUint128, TUint128, TUint256, TUint256]);
    level TUint512 (TAdd512, TSub512, U512) over TUint256 (TAdd256, TSub256) -> TUint1024
        lit(512 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64, TUint128, TUint128, TUint256, TUint256, TUint512, TUint512]);
    level TUint1024 (TAdd1024, TSub1024, U1024) over TUint512 (TAdd512, TSub512) -> TUint2048
        lit(1024 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64, TUint128, TUint128, TUint256, TUint256, TUint512, TUint512, TUint1024, TUint1024]);
    level TUint2048 (TAdd2048, TSub2048, U2048) over TUint1024 (TAdd1024, TSub1024) -> TUint4096
        lit(2048 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64, TUint128, TUint128, TUint256, TUint256, TUint512, TUint512, TUint1024, TUint1024, TUint2048, TUint2048]);
    top TUint4096 (TAdd4096, TSub4096, U4096) over TUint2048 (TAdd2048, TSub2048)
        lit(4096 => [TUint8, TUint8, TUint16, TUint16, TUint32, TUint32, TUint64, TUint64, TUint128, TUint128, TUint256, TUint256, TUint512, TUint512, TUint1024, TUint1024, TUint2048, TUint2048, TUint4096, TUint4096]);
}
