//! End-to-end compile-time and runtime verification tests for the Tier 1
//! fixed-width unsigned doubling tower (`TNibble` + `TUint8`..`TUint2048`,
//! including compile-time `TUint1024::Mul<A, B> -> TUint2048`).

use core::cmp::Ordering;

use du_t3::Unit;
use du_t3::std::TBool;

use du_t3_dx_bench::fixed::{
    TAdd8, TAdd16, TAdd1024, TSub8, TSub16, TSub1024, TUint8, TUint16, TUint32, TUint64,
    TUint128, TUint256, TUint512, TUint1024, U8, U16, U32, U64, U128, U256, U512, U1024,
};
use du_t3_dx_bench::nibble::{TAddNibble, TMulNibble, TNibble, TSubNibble};
use du_t3_dx_bench::{reify, to_hex};

type Nib0 = TNibble::lit!(0x0);
type Nib1 = TNibble::lit!(0x1);
type Nib7 = TNibble::lit!(0x7);
type NibA = TNibble::lit!(0xA);
type NibE = TNibble::lit!(0xE);
type NibF = TNibble::lit!(0xF);

type Byte00 = U8<Nib0, Nib0>;
type Byte01 = U8<Nib0, Nib1>;
type Byte7A = U8<Nib7, NibA>;
type ByteFF = U8<NibF, NibF>;

type WordFFFF = U16<ByteFF, ByteFF>;
type Word0001 = U16<Byte00, Byte01>;
type Word0000 = U16<Byte00, Byte00>;

type DwordFFFFFFFF = U32<WordFFFF, WordFFFF>;
type Dword00000000 = U32<Word0000, Word0000>;
type Dword00000001 = U32<Word0000, Word0001>;

type QwordLoMax32 = U64<Dword00000000, DwordFFFFFFFF>;
type QwordZero = U64<Dword00000000, Dword00000000>;
type QwordOne = U64<Dword00000000, Dword00000001>;

type U128Zero = U128<QwordZero, QwordZero>;
type U128LoMax32 = U128<QwordZero, QwordLoMax32>;
type U128One = U128<QwordZero, QwordOne>;

type U256Zero = U256<U128Zero, U128Zero>;
type U256LoMax32 = U256<U128Zero, U128LoMax32>;
type U256One = U256<U128Zero, U128One>;

type U512Zero = U512<U256Zero, U256Zero>;
type U512LoMax32 = U512<U256Zero, U256LoMax32>;
type U512One = U512<U256Zero, U256One>;

type U1024LoMax32 = U1024<U512Zero, U512LoMax32>;
type U1024One = U1024<U512Zero, U512One>;
type U1024HiLo = U1024<U512One, U512LoMax32>;

#[test]
fn nibble_ops_exact() {
    type Add15 = TNibble::Add<NibF, NibF, TBool::True>;
    const {
        assert!(reify::<bool, TAddNibble::Carry<Add15>>());
        assert!(reify::<u8, TAddNibble::Nibble<Add15>>() == 15);
    }

    type SubBorrow = TNibble::Sub<Nib0, Nib1, TBool::False>;
    const {
        assert!(reify::<bool, TSubNibble::Borrow<SubBorrow>>());
        assert!(reify::<u8, TSubNibble::Nibble<SubBorrow>>() == 15);
    }

    type SubExact = TNibble::Sub<NibF, NibA, TBool::True>;
    const {
        assert!(!reify::<bool, TSubNibble::Borrow<SubExact>>());
        assert!(reify::<u8, TSubNibble::Nibble<SubExact>>() == 4);
    }

    const {
        assert!(matches!(reify::<Ordering, TNibble::Cmp<Nib7, NibA>>(), Ordering::Less));
        assert!(matches!(reify::<Ordering, TNibble::Cmp<NibE, NibE>>(), Ordering::Equal));
        assert!(matches!(reify::<Ordering, TNibble::Cmp<NibF, Nib7>>(), Ordering::Greater));
    }

    type Prod = TNibble::Mul<NibF, NibE>;
    const {
        assert!(reify::<u8, TMulNibble::Hi<Prod>>() == 13);
        assert!(reify::<u8, TMulNibble::Lo<Prod>>() == 2);
    }
    assert_eq!(reify::<u8, TMulNibble::Hi<Prod>>() * 16 + reify::<u8, TMulNibble::Lo<Prod>>(), 210);
}

#[test]
fn uint8_and_uint16_ops_exact() {
    type AddCarry8 = TUint8::AddWithCarry<ByteFF, Byte01, TBool::False>;
    const {
        assert!(reify::<bool, TAdd8::Carry<AddCarry8>>());
        assert!(reify::<u8, TAdd8::Val<AddCarry8>>() == 0);
    }
    assert_eq!(reify::<u8, TUint8::Add<Byte7A, Byte01>>(), 0x7B);

    type Sub8 = TUint8::SubWithBorrow<Byte00, Byte01, TBool::False>;
    const {
        assert!(reify::<bool, TSub8::Borrow<Sub8>>());
        assert!(reify::<u8, TSub8::Val<Sub8>>() == 0xFF);
    }

    const {
        assert!(matches!(reify::<Ordering, TUint8::Cmp<Byte7A, ByteFF>>(), Ordering::Less));
        assert!(matches!(reify::<Ordering, TUint8::Cmp<ByteFF, ByteFF>>(), Ordering::Equal));
        assert!(matches!(reify::<Ordering, TUint8::Cmp<ByteFF, Byte01>>(), Ordering::Greater));
    }

    type Mul8 = TUint8::Mul<ByteFF, ByteFF>;
    const {
        assert!(reify::<u16, Mul8>() == 0xFE01);
    }
    assert_eq!(to_hex::<Mul8>(), "fe01");

    type Add16 = TUint16::AddWithCarry<WordFFFF, Word0001, TBool::False>;
    const {
        assert!(reify::<bool, TAdd16::Carry<Add16>>());
        assert!(reify::<u16, TAdd16::Val<Add16>>() == 0);
    }

    type Sub16 = TUint16::SubWithBorrow<Word0000, Word0001, TBool::False>;
    const {
        assert!(reify::<bool, TSub16::Borrow<Sub16>>());
        assert!(reify::<u16, TSub16::Val<Sub16>>() == 0xFFFF);
    }

    const {
        assert!(matches!(reify::<Ordering, TUint16::Cmp<Word0001, WordFFFF>>(), Ordering::Less));
        assert!(matches!(reify::<Ordering, TUint16::Cmp<WordFFFF, WordFFFF>>(), Ordering::Equal));
    }

    type Mul16 = TUint16::Mul<WordFFFF, WordFFFF>;
    const {
        assert!(reify::<u32, Mul16>() == 0xFFFE_0001);
    }
    assert_eq!(to_hex::<Mul16>(), "fffe0001");
}

#[test]
fn uint32_to_uint1024_karatsuba_exact() {
    type Mul32 = TUint32::Mul<DwordFFFFFFFF, DwordFFFFFFFF>;
    const {
        assert!(reify::<u64, Mul32>() == 0xFFFF_FFFE_0000_0001);
    }
    assert_eq!(to_hex::<Mul32>(), "fffffffe00000001");

    type Mul64 = TUint64::Mul<QwordLoMax32, QwordLoMax32>;
    const {
        assert!(reify::<u128, Mul64>() == 0xFFFF_FFFE_0000_0001);
    }

    type Add1024 = TUint1024::AddWithCarry<U1024LoMax32, U1024One, TBool::False>;
    const {
        assert!(!reify::<bool, TAdd1024::Carry<Add1024>>());
        assert!(reify::<[u64; 16], TAdd1024::Val<Add1024>>()[0] == 0x1_0000_0000);
    }

    type Sub1024 = TUint1024::SubWithBorrow<TUint1024::Zero<Unit::Tt>, U1024One, TBool::False>;
    const {
        assert!(reify::<bool, TSub1024::Borrow<Sub1024>>());
        assert!(reify::<[u64; 16], TSub1024::Val<Sub1024>>()[0] == u64::MAX);
        assert!(reify::<[u64; 16], TSub1024::Val<Sub1024>>()[15] == u64::MAX);
    }

    /// `(2^32 - 1)^2 = 0xFFFF_FFFE_0000_0001` inside full `TUint1024::Mul -> TUint2048`.
    type Prod1024A = TUint1024::Mul<U1024LoMax32, U1024LoMax32>;
    const LIMBS_A: [u64; 32] = reify::<[u64; 32], Prod1024A>();
    const {
        assert!(LIMBS_A[0] == 0xFFFF_FFFE_0000_0001);
        assert!(LIMBS_A[1] == 0);
        assert!(LIMBS_A[31] == 0);
    }
    assert_eq!(to_hex::<Prod1024A>().len(), 512);
    assert!(to_hex::<Prod1024A>().ends_with("fffffffe00000001"));

    /// `(2^512 + 2^32 - 1) * (2^512 + 2^32 - 1)` exercises both high and low
    /// 512-bit halves in `TUint1024::Mul -> TUint2048`:
    /// `= 2^1024 + 2*(2^32 - 1)*2^512 + (2^32 - 1)^2`.
    type Prod1024B = TUint1024::Mul<U1024HiLo, U1024HiLo>;
    const LIMBS_B: [u64; 32] = reify::<[u64; 32], Prod1024B>();
    const {
        assert!(LIMBS_B[0] == 0xFFFF_FFFE_0000_0001);
        assert!(LIMBS_B[8] == 0x0000_0001_FFFF_FFFE);
        assert!(LIMBS_B[16] == 1);
        assert!(LIMBS_B[31] == 0);
    }
}
