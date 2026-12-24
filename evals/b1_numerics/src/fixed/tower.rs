//! Fixed-width unsigned integer doubling tower (`TUint8` → `TUint2048`) built
//! over [`crate::nibble::TNibble`].
//!
//! `TUint32`..`TUint512` implement 3-multiplication additive Karatsuba widening
//! multiplication so `TUint1024::Mul<A, B>: TUint2048::Value` evaluates at
//! compile time in ~10× fewer nibble multiplications than schoolbook.
//!
//! Named typed holes (`?add8`, `?sub8`, `?cmp8`, `?mul8`, `?add16`, `?sub16`,
//! `?cmp16`, `?mul16`, `?add1024`, `?sub1024`, `?mul1024`) are left for
//! interactive refinement via `du_t3_mcp` / `cargo du-t3`.

du_t3::setup!();

use du_t3::std::{TBool, TOrdering};

use crate::nibble::{
    NibbleZero, TAddNibble, TBitDiff, TBitSum, TMulNibble, TNibble, TSubNibble,
};

du_t3::program! {
    use zenum TNibble;
    use zstruct TBitSum;
    use zstruct TBitDiff;
    use zstruct TAddNibble;
    use zstruct TSubNibble;
    use zstruct TMulNibble;
    use zfn TNibble::{
        Add as NibbleAdd,
        AddBit,
        Cmp as NibbleCmp,
        Mul as NibbleMul,
        Sel as NibbleSel,
        Sub as NibbleSub,
        SubBit,
    };
    use zfn TBool::{And, Or};

    /// 8-bit unsigned integer: `16 * Hi + Lo`.
    zstruct TUint8 {
        type Hi: TNibble::Value;
        type Lo: TNibble::Value;
    }

    /// 8-bit addition result with carry-out: `256 * Carry + Val`.
    zstruct TAdd8 {
        type Carry: TBool::Value;
        type Val: TUint8::Value;
    }

    /// 8-bit subtraction result with borrow-out: `Val - 256 * Borrow`.
    zstruct TSub8 {
        type Borrow: TBool::Value;
        type Val: TUint8::Value;
    }

    /// 16-bit unsigned integer: `256 * Hi + Lo`.
    zstruct TUint16 {
        type Hi: TUint8::Value;
        type Lo: TUint8::Value;
    }

    /// 16-bit addition result with carry-out: `65536 * Carry + Val`.
    zstruct TAdd16 {
        type Carry: TBool::Value;
        type Val: TUint16::Value;
    }

    /// 16-bit subtraction result with borrow-out: `Val - 65536 * Borrow`.
    zstruct TSub16 {
        type Borrow: TBool::Value;
        type Val: TUint16::Value;
    }

    /// 32-bit unsigned integer: `2^16 * Hi + Lo`.
    zstruct TUint32 {
        type Hi: TUint16::Value;
        type Lo: TUint16::Value;
    }

    /// 32-bit addition result with carry-out.
    zstruct TAdd32 {
        type Carry: TBool::Value;
        type Val: TUint32::Value;
    }

    /// 32-bit subtraction result with borrow-out.
    zstruct TSub32 {
        type Borrow: TBool::Value;
        type Val: TUint32::Value;
    }

    /// 64-bit unsigned integer: `2^32 * Hi + Lo`.
    zstruct TUint64 {
        type Hi: TUint32::Value;
        type Lo: TUint32::Value;
    }

    /// 64-bit addition result with carry-out.
    zstruct TAdd64 {
        type Carry: TBool::Value;
        type Val: TUint64::Value;
    }

    /// 64-bit subtraction result with borrow-out.
    zstruct TSub64 {
        type Borrow: TBool::Value;
        type Val: TUint64::Value;
    }

    /// 128-bit unsigned integer: `2^64 * Hi + Lo`.
    zstruct TUint128 {
        type Hi: TUint64::Value;
        type Lo: TUint64::Value;
    }

    /// 128-bit addition result with carry-out.
    zstruct TAdd128 {
        type Carry: TBool::Value;
        type Val: TUint128::Value;
    }

    /// 128-bit subtraction result with borrow-out.
    zstruct TSub128 {
        type Borrow: TBool::Value;
        type Val: TUint128::Value;
    }

    /// 256-bit unsigned integer: `2^128 * Hi + Lo`.
    zstruct TUint256 {
        type Hi: TUint128::Value;
        type Lo: TUint128::Value;
    }

    /// 256-bit addition result with carry-out.
    zstruct TAdd256 {
        type Carry: TBool::Value;
        type Val: TUint256::Value;
    }

    /// 256-bit subtraction result with borrow-out.
    zstruct TSub256 {
        type Borrow: TBool::Value;
        type Val: TUint256::Value;
    }

    /// 512-bit unsigned integer: `2^256 * Hi + Lo`.
    zstruct TUint512 {
        type Hi: TUint256::Value;
        type Lo: TUint256::Value;
    }

    /// 512-bit addition result with carry-out.
    zstruct TAdd512 {
        type Carry: TBool::Value;
        type Val: TUint512::Value;
    }

    /// 512-bit subtraction result with borrow-out.
    zstruct TSub512 {
        type Borrow: TBool::Value;
        type Val: TUint512::Value;
    }

    /// 1024-bit unsigned integer: `2^512 * Hi + Lo`.
    zstruct TUint1024 {
        type Hi: TUint512::Value;
        type Lo: TUint512::Value;
    }

    /// 1024-bit addition result with carry-out.
    zstruct TAdd1024 {
        type Carry: TBool::Value;
        type Val: TUint1024::Value;
    }

    /// 1024-bit subtraction result with borrow-out.
    zstruct TSub1024 {
        type Borrow: TBool::Value;
        type Val: TUint1024::Value;
    }

    /// 2048-bit unsigned integer: `2^1024 * Hi + Lo` (exact `TUint1024 * TUint1024` product).
    zstruct TUint2048 {
        type Hi: TUint1024::Value;
        type Lo: TUint1024::Value;
    }

    impl zstruct TUint8 {
        /// Constant zero (`0x00`).
        zfn Zero<U: Unit::Value>: TUint8::Value {
            TUint8::Value {
                type Hi = NibbleZero;
                type Lo = NibbleZero;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint8::Value, OnFalse: TUint8::Value>: TUint8::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 8-bit addition with carry-in: `A + B + CarryIn = 256 * Carry + Val`.
        zfn AddWithCarry<A: TUint8::Value, B: TUint8::Value, CarryIn: TBool::Value>: TAdd8::Value {
            ?add8
        }

        /// Wrapping 8-bit addition.
        zfn Add<A: TUint8::Value, B: TUint8::Value>: TUint8::Value {
            TAdd8::Val<TUint8::AddWithCarry<A, B, TBool::False>>
        }

        /// 8-bit subtraction with borrow-in: `A - B - BorrowIn = Val - 256 * Borrow`.
        zfn SubWithBorrow<A: TUint8::Value, B: TUint8::Value, BorrowIn: TBool::Value>: TSub8::Value {
            ?sub8
        }

        /// Compare two 8-bit unsigned integers.
        zfn Cmp<A: TUint8::Value, B: TUint8::Value>: TOrdering::Value {
            ?cmp8
        }

        /// Widening 8-bit × 8-bit multiplication: `A * B -> TUint16`.
        zfn Mul<A: TUint8::Value, B: TUint8::Value>: TUint16::Value {
            ?mul8
        }
    }

    impl zstruct TUint16 {
        /// Constant zero (`0x0000`).
        zfn Zero<U: Unit::Value>: TUint16::Value {
            TUint16::Value {
                type Hi = TUint8::Zero<Unit::Tt>;
                type Lo = TUint8::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint16::Value, OnFalse: TUint16::Value>: TUint16::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 16-bit addition with carry-in.
        zfn AddWithCarry<A: TUint16::Value, B: TUint16::Value, CarryIn: TBool::Value>: TAdd16::Value {
            ?add16
        }

        /// Wrapping 16-bit addition.
        zfn Add<A: TUint16::Value, B: TUint16::Value>: TUint16::Value {
            TAdd16::Val<TUint16::AddWithCarry<A, B, TBool::False>>
        }

        /// 16-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint16::Value, B: TUint16::Value, BorrowIn: TBool::Value>: TSub16::Value {
            ?sub16
        }

        /// Compare two 16-bit unsigned integers.
        zfn Cmp<A: TUint16::Value, B: TUint16::Value>: TOrdering::Value {
            ?cmp16
        }

        /// Widening 16-bit × 16-bit multiplication: `A * B -> TUint32`.
        zfn Mul<A: TUint16::Value, B: TUint16::Value>: TUint32::Value {
            ?mul16
        }
    }

    impl zstruct TUint32 {
        /// Constant zero.
        zfn Zero<U: Unit::Value>: TUint32::Value {
            TUint32::Value {
                type Hi = TUint16::Zero<Unit::Tt>;
                type Lo = TUint16::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint32::Value, OnFalse: TUint32::Value>: TUint32::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 32-bit addition with carry-in.
        zfn AddWithCarry<A: TUint32::Value, B: TUint32::Value, CarryIn: TBool::Value>: TAdd32::Value {
            let LoSum: TAdd16::Value = TUint16::AddWithCarry<TUint32::Lo<A>, TUint32::Lo<B>, CarryIn>;
            let HiSum: TAdd16::Value = TUint16::AddWithCarry<TUint32::Hi<A>, TUint32::Hi<B>, TAdd16::Carry<LoSum>>;
            TAdd32::Value {
                type Carry = TAdd16::Carry<HiSum>;
                type Val = TUint32::Value {
                    type Hi = TAdd16::Val<HiSum>;
                    type Lo = TAdd16::Val<LoSum>;
                };
            }
        }

        /// Wrapping 32-bit addition.
        zfn Add<A: TUint32::Value, B: TUint32::Value>: TUint32::Value {
            TAdd32::Val<TUint32::AddWithCarry<A, B, TBool::False>>
        }

        /// 32-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint32::Value, B: TUint32::Value, BorrowIn: TBool::Value>: TSub32::Value {
            let LoSub: TSub16::Value = TUint16::SubWithBorrow<TUint32::Lo<A>, TUint32::Lo<B>, BorrowIn>;
            let HiSub: TSub16::Value = TUint16::SubWithBorrow<TUint32::Hi<A>, TUint32::Hi<B>, TSub16::Borrow<LoSub>>;
            TSub32::Value {
                type Borrow = TSub16::Borrow<HiSub>;
                type Val = TUint32::Value {
                    type Hi = TSub16::Val<HiSub>;
                    type Lo = TSub16::Val<LoSub>;
                };
            }
        }

        /// Widening 32-bit × 32-bit Karatsuba multiplication: `A * B -> TUint64`.
        zfn Mul<A: TUint32::Value, B: TUint32::Value>: TUint64::Value {
            let Z0: TUint32::Value = TUint16::Mul<TUint32::Lo<A>, TUint32::Lo<B>>;
            let Z2: TUint32::Value = TUint16::Mul<TUint32::Hi<A>, TUint32::Hi<B>>;
            let SA: TAdd16::Value = TUint16::AddWithCarry<TUint32::Hi<A>, TUint32::Lo<A>, TBool::False>;
            let SB: TAdd16::Value = TUint16::AddWithCarry<TUint32::Hi<B>, TUint32::Lo<B>, TBool::False>;
            let Pmid: TUint32::Value = TUint16::Mul<TAdd16::Val<SA>, TAdd16::Val<SB>>;
            let Z16: TUint16::Value = TUint16::Zero<Unit::Tt>;
            let TermA: TUint16::Value = TUint16::Sel<TAdd16::Carry<SA>, TAdd16::Val<SB>, Z16>;
            let TermB: TUint16::Value = TUint16::Sel<TAdd16::Carry<SB>, TAdd16::Val<SA>, Z16>;
            let M1: TAdd16::Value = TUint16::AddWithCarry<TUint32::Hi<Pmid>, TermA, TBool::False>;
            let M2: TAdd16::Value = TUint16::AddWithCarry<TAdd16::Val<M1>, TermB, TBool::False>;
            let Top0: TBitSum::Value = AddBit<And<TAdd16::Carry<SA>, TAdd16::Carry<SB>>, TAdd16::Carry<M1>, TAdd16::Carry<M2>>;
            let Pfull: TUint32::Value = TUint32::Value {
                type Hi = TAdd16::Val<M2>;
                type Lo = TUint32::Lo<Pmid>;
            };
            let D1: TSub32::Value = TUint32::SubWithBorrow<Pfull, Z0, TBool::False>;
            let T1Lo: TBitDiff::Value = SubBit<TBitSum::Sum<Top0>, TSub32::Borrow<D1>, TBool::False>;
            let D2: TSub32::Value = TUint32::SubWithBorrow<TSub32::Val<D1>, Z2, TBool::False>;
            let T2Lo: TBitDiff::Value = SubBit<TBitDiff::Diff<T1Lo>, TSub32::Borrow<D2>, TBool::False>;
            let Mid: TUint32::Value = TSub32::Val<D2>;
            let R1: TAdd16::Value = TUint16::AddWithCarry<TUint32::Hi<Z0>, TUint32::Lo<Mid>, TBool::False>;
            let R2: TAdd16::Value = TUint16::AddWithCarry<TUint32::Lo<Z2>, TUint32::Hi<Mid>, TAdd16::Carry<R1>>;
            let R3a: TAdd16::Value = TUint16::AddWithCarry<TUint32::Hi<Z2>, Z16, TBitDiff::Diff<T2Lo>>;
            let R3b: TAdd16::Value = TUint16::AddWithCarry<TAdd16::Val<R3a>, Z16, TAdd16::Carry<R2>>;
            TUint64::Value {
                type Hi = TUint32::Value {
                    type Hi = TAdd16::Val<R3b>;
                    type Lo = TAdd16::Val<R2>;
                };
                type Lo = TUint32::Value {
                    type Hi = TAdd16::Val<R1>;
                    type Lo = TUint32::Lo<Z0>;
                };
            }
        }
    }

    impl zstruct TUint64 {
        /// Constant zero.
        zfn Zero<U: Unit::Value>: TUint64::Value {
            TUint64::Value {
                type Hi = TUint32::Zero<Unit::Tt>;
                type Lo = TUint32::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint64::Value, OnFalse: TUint64::Value>: TUint64::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 64-bit addition with carry-in.
        zfn AddWithCarry<A: TUint64::Value, B: TUint64::Value, CarryIn: TBool::Value>: TAdd64::Value {
            let LoSum: TAdd32::Value = TUint32::AddWithCarry<TUint64::Lo<A>, TUint64::Lo<B>, CarryIn>;
            let HiSum: TAdd32::Value = TUint32::AddWithCarry<TUint64::Hi<A>, TUint64::Hi<B>, TAdd32::Carry<LoSum>>;
            TAdd64::Value {
                type Carry = TAdd32::Carry<HiSum>;
                type Val = TUint64::Value {
                    type Hi = TAdd32::Val<HiSum>;
                    type Lo = TAdd32::Val<LoSum>;
                };
            }
        }

        /// Wrapping 64-bit addition.
        zfn Add<A: TUint64::Value, B: TUint64::Value>: TUint64::Value {
            TAdd64::Val<TUint64::AddWithCarry<A, B, TBool::False>>
        }

        /// 64-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint64::Value, B: TUint64::Value, BorrowIn: TBool::Value>: TSub64::Value {
            let LoSub: TSub32::Value = TUint32::SubWithBorrow<TUint64::Lo<A>, TUint64::Lo<B>, BorrowIn>;
            let HiSub: TSub32::Value = TUint32::SubWithBorrow<TUint64::Hi<A>, TUint64::Hi<B>, TSub32::Borrow<LoSub>>;
            TSub64::Value {
                type Borrow = TSub32::Borrow<HiSub>;
                type Val = TUint64::Value {
                    type Hi = TSub32::Val<HiSub>;
                    type Lo = TSub32::Val<LoSub>;
                };
            }
        }

        /// Widening 64-bit × 64-bit Karatsuba multiplication: `A * B -> TUint128`.
        zfn Mul<A: TUint64::Value, B: TUint64::Value>: TUint128::Value {
            let Z0: TUint64::Value = TUint32::Mul<TUint64::Lo<A>, TUint64::Lo<B>>;
            let Z2: TUint64::Value = TUint32::Mul<TUint64::Hi<A>, TUint64::Hi<B>>;
            let SA: TAdd32::Value = TUint32::AddWithCarry<TUint64::Hi<A>, TUint64::Lo<A>, TBool::False>;
            let SB: TAdd32::Value = TUint32::AddWithCarry<TUint64::Hi<B>, TUint64::Lo<B>, TBool::False>;
            let Pmid: TUint64::Value = TUint32::Mul<TAdd32::Val<SA>, TAdd32::Val<SB>>;
            let Z32: TUint32::Value = TUint32::Zero<Unit::Tt>;
            let TermA: TUint32::Value = TUint32::Sel<TAdd32::Carry<SA>, TAdd32::Val<SB>, Z32>;
            let TermB: TUint32::Value = TUint32::Sel<TAdd32::Carry<SB>, TAdd32::Val<SA>, Z32>;
            let M1: TAdd32::Value = TUint32::AddWithCarry<TUint64::Hi<Pmid>, TermA, TBool::False>;
            let M2: TAdd32::Value = TUint32::AddWithCarry<TAdd32::Val<M1>, TermB, TBool::False>;
            let Top0: TBitSum::Value = AddBit<And<TAdd32::Carry<SA>, TAdd32::Carry<SB>>, TAdd32::Carry<M1>, TAdd32::Carry<M2>>;
            let Pfull: TUint64::Value = TUint64::Value {
                type Hi = TAdd32::Val<M2>;
                type Lo = TUint64::Lo<Pmid>;
            };
            let D1: TSub64::Value = TUint64::SubWithBorrow<Pfull, Z0, TBool::False>;
            let T1Lo: TBitDiff::Value = SubBit<TBitSum::Sum<Top0>, TSub64::Borrow<D1>, TBool::False>;
            let D2: TSub64::Value = TUint64::SubWithBorrow<TSub64::Val<D1>, Z2, TBool::False>;
            let T2Lo: TBitDiff::Value = SubBit<TBitDiff::Diff<T1Lo>, TSub64::Borrow<D2>, TBool::False>;
            let Mid: TUint64::Value = TSub64::Val<D2>;
            let R1: TAdd32::Value = TUint32::AddWithCarry<TUint64::Hi<Z0>, TUint64::Lo<Mid>, TBool::False>;
            let R2: TAdd32::Value = TUint32::AddWithCarry<TUint64::Lo<Z2>, TUint64::Hi<Mid>, TAdd32::Carry<R1>>;
            let R3a: TAdd32::Value = TUint32::AddWithCarry<TUint64::Hi<Z2>, Z32, TBitDiff::Diff<T2Lo>>;
            let R3b: TAdd32::Value = TUint32::AddWithCarry<TAdd32::Val<R3a>, Z32, TAdd32::Carry<R2>>;
            TUint128::Value {
                type Hi = TUint64::Value {
                    type Hi = TAdd32::Val<R3b>;
                    type Lo = TAdd32::Val<R2>;
                };
                type Lo = TUint64::Value {
                    type Hi = TAdd32::Val<R1>;
                    type Lo = TUint64::Lo<Z0>;
                };
            }
        }
    }

    impl zstruct TUint128 {
        /// Constant zero.
        zfn Zero<U: Unit::Value>: TUint128::Value {
            TUint128::Value {
                type Hi = TUint64::Zero<Unit::Tt>;
                type Lo = TUint64::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint128::Value, OnFalse: TUint128::Value>: TUint128::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 128-bit addition with carry-in.
        zfn AddWithCarry<A: TUint128::Value, B: TUint128::Value, CarryIn: TBool::Value>: TAdd128::Value {
            let LoSum: TAdd64::Value = TUint64::AddWithCarry<TUint128::Lo<A>, TUint128::Lo<B>, CarryIn>;
            let HiSum: TAdd64::Value = TUint64::AddWithCarry<TUint128::Hi<A>, TUint128::Hi<B>, TAdd64::Carry<LoSum>>;
            TAdd128::Value {
                type Carry = TAdd64::Carry<HiSum>;
                type Val = TUint128::Value {
                    type Hi = TAdd64::Val<HiSum>;
                    type Lo = TAdd64::Val<LoSum>;
                };
            }
        }

        /// Wrapping 128-bit addition.
        zfn Add<A: TUint128::Value, B: TUint128::Value>: TUint128::Value {
            TAdd128::Val<TUint128::AddWithCarry<A, B, TBool::False>>
        }

        /// 128-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint128::Value, B: TUint128::Value, BorrowIn: TBool::Value>: TSub128::Value {
            let LoSub: TSub64::Value = TUint64::SubWithBorrow<TUint128::Lo<A>, TUint128::Lo<B>, BorrowIn>;
            let HiSub: TSub64::Value = TUint64::SubWithBorrow<TUint128::Hi<A>, TUint128::Hi<B>, TSub64::Borrow<LoSub>>;
            TSub128::Value {
                type Borrow = TSub64::Borrow<HiSub>;
                type Val = TUint128::Value {
                    type Hi = TSub64::Val<HiSub>;
                    type Lo = TSub64::Val<LoSub>;
                };
            }
        }

        /// Widening 128-bit × 128-bit Karatsuba multiplication: `A * B -> TUint256`.
        zfn Mul<A: TUint128::Value, B: TUint128::Value>: TUint256::Value {
            let Z0: TUint128::Value = TUint64::Mul<TUint128::Lo<A>, TUint128::Lo<B>>;
            let Z2: TUint128::Value = TUint64::Mul<TUint128::Hi<A>, TUint128::Hi<B>>;
            let SA: TAdd64::Value = TUint64::AddWithCarry<TUint128::Hi<A>, TUint128::Lo<A>, TBool::False>;
            let SB: TAdd64::Value = TUint64::AddWithCarry<TUint128::Hi<B>, TUint128::Lo<B>, TBool::False>;
            let Pmid: TUint128::Value = TUint64::Mul<TAdd64::Val<SA>, TAdd64::Val<SB>>;
            let Z64: TUint64::Value = TUint64::Zero<Unit::Tt>;
            let TermA: TUint64::Value = TUint64::Sel<TAdd64::Carry<SA>, TAdd64::Val<SB>, Z64>;
            let TermB: TUint64::Value = TUint64::Sel<TAdd64::Carry<SB>, TAdd64::Val<SA>, Z64>;
            let M1: TAdd64::Value = TUint64::AddWithCarry<TUint128::Hi<Pmid>, TermA, TBool::False>;
            let M2: TAdd64::Value = TUint64::AddWithCarry<TAdd64::Val<M1>, TermB, TBool::False>;
            let Top0: TBitSum::Value = AddBit<And<TAdd64::Carry<SA>, TAdd64::Carry<SB>>, TAdd64::Carry<M1>, TAdd64::Carry<M2>>;
            let Pfull: TUint128::Value = TUint128::Value {
                type Hi = TAdd64::Val<M2>;
                type Lo = TUint128::Lo<Pmid>;
            };
            let D1: TSub128::Value = TUint128::SubWithBorrow<Pfull, Z0, TBool::False>;
            let T1Lo: TBitDiff::Value = SubBit<TBitSum::Sum<Top0>, TSub128::Borrow<D1>, TBool::False>;
            let D2: TSub128::Value = TUint128::SubWithBorrow<TSub128::Val<D1>, Z2, TBool::False>;
            let T2Lo: TBitDiff::Value = SubBit<TBitDiff::Diff<T1Lo>, TSub128::Borrow<D2>, TBool::False>;
            let Mid: TUint128::Value = TSub128::Val<D2>;
            let R1: TAdd64::Value = TUint64::AddWithCarry<TUint128::Hi<Z0>, TUint128::Lo<Mid>, TBool::False>;
            let R2: TAdd64::Value = TUint64::AddWithCarry<TUint128::Lo<Z2>, TUint128::Hi<Mid>, TAdd64::Carry<R1>>;
            let R3a: TAdd64::Value = TUint64::AddWithCarry<TUint128::Hi<Z2>, Z64, TBitDiff::Diff<T2Lo>>;
            let R3b: TAdd64::Value = TUint64::AddWithCarry<TAdd64::Val<R3a>, Z64, TAdd64::Carry<R2>>;
            TUint256::Value {
                type Hi = TUint128::Value {
                    type Hi = TAdd64::Val<R3b>;
                    type Lo = TAdd64::Val<R2>;
                };
                type Lo = TUint128::Value {
                    type Hi = TAdd64::Val<R1>;
                    type Lo = TUint128::Lo<Z0>;
                };
            }
        }
    }

    impl zstruct TUint256 {
        /// Constant zero.
        zfn Zero<U: Unit::Value>: TUint256::Value {
            TUint256::Value {
                type Hi = TUint128::Zero<Unit::Tt>;
                type Lo = TUint128::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint256::Value, OnFalse: TUint256::Value>: TUint256::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 256-bit addition with carry-in.
        zfn AddWithCarry<A: TUint256::Value, B: TUint256::Value, CarryIn: TBool::Value>: TAdd256::Value {
            let LoSum: TAdd128::Value = TUint128::AddWithCarry<TUint256::Lo<A>, TUint256::Lo<B>, CarryIn>;
            let HiSum: TAdd128::Value = TUint128::AddWithCarry<TUint256::Hi<A>, TUint256::Hi<B>, TAdd128::Carry<LoSum>>;
            TAdd256::Value {
                type Carry = TAdd128::Carry<HiSum>;
                type Val = TUint256::Value {
                    type Hi = TAdd128::Val<HiSum>;
                    type Lo = TAdd128::Val<LoSum>;
                };
            }
        }

        /// Wrapping 256-bit addition.
        zfn Add<A: TUint256::Value, B: TUint256::Value>: TUint256::Value {
            TAdd256::Val<TUint256::AddWithCarry<A, B, TBool::False>>
        }

        /// 256-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint256::Value, B: TUint256::Value, BorrowIn: TBool::Value>: TSub256::Value {
            let LoSub: TSub128::Value = TUint128::SubWithBorrow<TUint256::Lo<A>, TUint256::Lo<B>, BorrowIn>;
            let HiSub: TSub128::Value = TUint128::SubWithBorrow<TUint256::Hi<A>, TUint256::Hi<B>, TSub128::Borrow<LoSub>>;
            TSub256::Value {
                type Borrow = TSub128::Borrow<HiSub>;
                type Val = TUint256::Value {
                    type Hi = TSub128::Val<HiSub>;
                    type Lo = TSub128::Val<LoSub>;
                };
            }
        }

        /// Widening 256-bit × 256-bit Karatsuba multiplication: `A * B -> TUint512`.
        zfn Mul<A: TUint256::Value, B: TUint256::Value>: TUint512::Value {
            let Z0: TUint256::Value = TUint128::Mul<TUint256::Lo<A>, TUint256::Lo<B>>;
            let Z2: TUint256::Value = TUint128::Mul<TUint256::Hi<A>, TUint256::Hi<B>>;
            let SA: TAdd128::Value = TUint128::AddWithCarry<TUint256::Hi<A>, TUint256::Lo<A>, TBool::False>;
            let SB: TAdd128::Value = TUint128::AddWithCarry<TUint256::Hi<B>, TUint256::Lo<B>, TBool::False>;
            let Pmid: TUint256::Value = TUint128::Mul<TAdd128::Val<SA>, TAdd128::Val<SB>>;
            let Z128: TUint128::Value = TUint128::Zero<Unit::Tt>;
            let TermA: TUint128::Value = TUint128::Sel<TAdd128::Carry<SA>, TAdd128::Val<SB>, Z128>;
            let TermB: TUint128::Value = TUint128::Sel<TAdd128::Carry<SB>, TAdd128::Val<SA>, Z128>;
            let M1: TAdd128::Value = TUint128::AddWithCarry<TUint256::Hi<Pmid>, TermA, TBool::False>;
            let M2: TAdd128::Value = TUint128::AddWithCarry<TAdd128::Val<M1>, TermB, TBool::False>;
            let Top0: TBitSum::Value = AddBit<And<TAdd128::Carry<SA>, TAdd128::Carry<SB>>, TAdd128::Carry<M1>, TAdd128::Carry<M2>>;
            let Pfull: TUint256::Value = TUint256::Value {
                type Hi = TAdd128::Val<M2>;
                type Lo = TUint256::Lo<Pmid>;
            };
            let D1: TSub256::Value = TUint256::SubWithBorrow<Pfull, Z0, TBool::False>;
            let T1Lo: TBitDiff::Value = SubBit<TBitSum::Sum<Top0>, TSub256::Borrow<D1>, TBool::False>;
            let D2: TSub256::Value = TUint256::SubWithBorrow<TSub256::Val<D1>, Z2, TBool::False>;
            let T2Lo: TBitDiff::Value = SubBit<TBitDiff::Diff<T1Lo>, TSub256::Borrow<D2>, TBool::False>;
            let Mid: TUint256::Value = TSub256::Val<D2>;
            let R1: TAdd128::Value = TUint128::AddWithCarry<TUint256::Hi<Z0>, TUint256::Lo<Mid>, TBool::False>;
            let R2: TAdd128::Value = TUint128::AddWithCarry<TUint256::Lo<Z2>, TUint256::Hi<Mid>, TAdd128::Carry<R1>>;
            let R3a: TAdd128::Value = TUint128::AddWithCarry<TUint256::Hi<Z2>, Z128, TBitDiff::Diff<T2Lo>>;
            let R3b: TAdd128::Value = TUint128::AddWithCarry<TAdd128::Val<R3a>, Z128, TAdd128::Carry<R2>>;
            TUint512::Value {
                type Hi = TUint256::Value {
                    type Hi = TAdd128::Val<R3b>;
                    type Lo = TAdd128::Val<R2>;
                };
                type Lo = TUint256::Value {
                    type Hi = TAdd128::Val<R1>;
                    type Lo = TUint256::Lo<Z0>;
                };
            }
        }
    }

    impl zstruct TUint512 {
        /// Constant zero.
        zfn Zero<U: Unit::Value>: TUint512::Value {
            TUint512::Value {
                type Hi = TUint256::Zero<Unit::Tt>;
                type Lo = TUint256::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint512::Value, OnFalse: TUint512::Value>: TUint512::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 512-bit addition with carry-in.
        zfn AddWithCarry<A: TUint512::Value, B: TUint512::Value, CarryIn: TBool::Value>: TAdd512::Value {
            let LoSum: TAdd256::Value = TUint256::AddWithCarry<TUint512::Lo<A>, TUint512::Lo<B>, CarryIn>;
            let HiSum: TAdd256::Value = TUint256::AddWithCarry<TUint512::Hi<A>, TUint512::Hi<B>, TAdd256::Carry<LoSum>>;
            TAdd512::Value {
                type Carry = TAdd256::Carry<HiSum>;
                type Val = TUint512::Value {
                    type Hi = TAdd256::Val<HiSum>;
                    type Lo = TAdd256::Val<LoSum>;
                };
            }
        }

        /// Wrapping 512-bit addition.
        zfn Add<A: TUint512::Value, B: TUint512::Value>: TUint512::Value {
            TAdd512::Val<TUint512::AddWithCarry<A, B, TBool::False>>
        }

        /// 512-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint512::Value, B: TUint512::Value, BorrowIn: TBool::Value>: TSub512::Value {
            let LoSub: TSub256::Value = TUint256::SubWithBorrow<TUint512::Lo<A>, TUint512::Lo<B>, BorrowIn>;
            let HiSub: TSub256::Value = TUint256::SubWithBorrow<TUint512::Hi<A>, TUint512::Hi<B>, TSub256::Borrow<LoSub>>;
            TSub512::Value {
                type Borrow = TSub256::Borrow<HiSub>;
                type Val = TUint512::Value {
                    type Hi = TSub256::Val<HiSub>;
                    type Lo = TSub256::Val<LoSub>;
                };
            }
        }

        /// Widening 512-bit × 512-bit Karatsuba multiplication: `A * B -> TUint1024`.
        zfn Mul<A: TUint512::Value, B: TUint512::Value>: TUint1024::Value {
            let Z0: TUint512::Value = TUint256::Mul<TUint512::Lo<A>, TUint512::Lo<B>>;
            let Z2: TUint512::Value = TUint256::Mul<TUint512::Hi<A>, TUint512::Hi<B>>;
            let SA: TAdd256::Value = TUint256::AddWithCarry<TUint512::Hi<A>, TUint512::Lo<A>, TBool::False>;
            let SB: TAdd256::Value = TUint256::AddWithCarry<TUint512::Hi<B>, TUint512::Lo<B>, TBool::False>;
            let Pmid: TUint512::Value = TUint256::Mul<TAdd256::Val<SA>, TAdd256::Val<SB>>;
            let Z256: TUint256::Value = TUint256::Zero<Unit::Tt>;
            let TermA: TUint256::Value = TUint256::Sel<TAdd256::Carry<SA>, TAdd256::Val<SB>, Z256>;
            let TermB: TUint256::Value = TUint256::Sel<TAdd256::Carry<SB>, TAdd256::Val<SA>, Z256>;
            let M1: TAdd256::Value = TUint256::AddWithCarry<TUint512::Hi<Pmid>, TermA, TBool::False>;
            let M2: TAdd256::Value = TUint256::AddWithCarry<TAdd256::Val<M1>, TermB, TBool::False>;
            let Top0: TBitSum::Value = AddBit<And<TAdd256::Carry<SA>, TAdd256::Carry<SB>>, TAdd256::Carry<M1>, TAdd256::Carry<M2>>;
            let Pfull: TUint512::Value = TUint512::Value {
                type Hi = TAdd256::Val<M2>;
                type Lo = TUint512::Lo<Pmid>;
            };
            let D1: TSub512::Value = TUint512::SubWithBorrow<Pfull, Z0, TBool::False>;
            let T1Lo: TBitDiff::Value = SubBit<TBitSum::Sum<Top0>, TSub512::Borrow<D1>, TBool::False>;
            let D2: TSub512::Value = TUint512::SubWithBorrow<TSub512::Val<D1>, Z2, TBool::False>;
            let T2Lo: TBitDiff::Value = SubBit<TBitDiff::Diff<T1Lo>, TSub512::Borrow<D2>, TBool::False>;
            let Mid: TUint512::Value = TSub512::Val<D2>;
            let R1: TAdd256::Value = TUint256::AddWithCarry<TUint512::Hi<Z0>, TUint512::Lo<Mid>, TBool::False>;
            let R2: TAdd256::Value = TUint256::AddWithCarry<TUint512::Lo<Z2>, TUint512::Hi<Mid>, TAdd256::Carry<R1>>;
            let R3a: TAdd256::Value = TUint256::AddWithCarry<TUint512::Hi<Z2>, Z256, TBitDiff::Diff<T2Lo>>;
            let R3b: TAdd256::Value = TUint256::AddWithCarry<TAdd256::Val<R3a>, Z256, TAdd256::Carry<R2>>;
            TUint1024::Value {
                type Hi = TUint512::Value {
                    type Hi = TAdd256::Val<R3b>;
                    type Lo = TAdd256::Val<R2>;
                };
                type Lo = TUint512::Value {
                    type Hi = TAdd256::Val<R1>;
                    type Lo = TUint512::Lo<Z0>;
                };
            }
        }
    }

    impl zstruct TUint1024 {
        /// Constant zero.
        zfn Zero<U: Unit::Value>: TUint1024::Value {
            TUint1024::Value {
                type Hi = TUint512::Zero<Unit::Tt>;
                type Lo = TUint512::Zero<Unit::Tt>;
            }
        }

        /// Select `OnTrue` when `Cond` is `True`, else `OnFalse`.
        zfn Sel<Cond: TBool::Value, OnTrue: TUint1024::Value, OnFalse: TUint1024::Value>: TUint1024::Value {
            match Cond {
                TBool::True => OnTrue,
                TBool::False => OnFalse,
            }
        }

        /// 1024-bit addition with carry-in.
        zfn AddWithCarry<A: TUint1024::Value, B: TUint1024::Value, CarryIn: TBool::Value>: TAdd1024::Value {
            ?add1024
        }

        /// Wrapping 1024-bit addition.
        zfn Add<A: TUint1024::Value, B: TUint1024::Value>: TUint1024::Value {
            TAdd1024::Val<TUint1024::AddWithCarry<A, B, TBool::False>>
        }

        /// 1024-bit subtraction with borrow-in.
        zfn SubWithBorrow<A: TUint1024::Value, B: TUint1024::Value, BorrowIn: TBool::Value>: TSub1024::Value {
            ?sub1024
        }

        /// Widening 1024-bit × 1024-bit multiplication: `A * B -> TUint2048`.
        zfn Mul<A: TUint1024::Value, B: TUint1024::Value>: TUint2048::Value {
            ?mul1024
        }
    }
}
