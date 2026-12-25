//! End-to-end tests for the expanded `du_t3::std` domains:
//! - Combinators (`TBool::{Xor, EqBool}`, `TFn2`, `TList::{Foldl, Foldr}`,
//!   `TVec::{Foldl, Foldr}`, `TFin::{ToNat, Weaken}`)
//! - Type-level UTF-8 strings (`TByte`, `TStr::lit!`, `Concat`, `Len`, `Eq`,
//!   `Reverse`, `StartsWith`, `to_str`)
//! - Arbitrary-precision radix domains (`TBin`, `TNNBin`, `TOct`, `TNNOct`,
//!   `TDec`, `TNNDec`, `THex`, `TNNHex`)
//! - Fixed-width `zstruct` doubling tower (`TNibble`, `TUint8`..`TUint4096`,
//!   including 4096-bit `TUint2048::Mul -> TUint4096`) cross-checked against
//!   `num_bigint::{BigInt, BigUint}` at default `recursion_limit = 128`.

#![cfg(feature = "std")]

use core::cmp::Ordering;

use num_bigint::{BigInt, BigUint};

du_t3::setup!();

use du_t3::std::{
    TAdd8, TAdd16, TAdd32, TAdd64, TAdd128, TAdd256, TAdd4096, TBin, TBool, TByte, TDec, TFin,
    TFn2, THex, TList, TMulNibble, TNNBin, TNNDec, TNNHex, TNNOct, TNat, TNibble, TOct, TOrdering,
    TStr, TSub8, TSub16, TSub32, TSub64, TSub128, TSub256, TSub4096, TUint8, TUint16, TUint32,
    TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048, TUint4096, TVec, reify, t_uint,
    to_hex,
};

fn big_from_limbs(limbs: &[u64]) -> BigUint {
    let mut bytes = Vec::with_capacity(limbs.len() * 8);
    for &w in limbs {
        bytes.extend_from_slice(&w.to_le_bytes());
    }
    BigUint::from_bytes_le(&bytes)
}

du_t3::program! {
    use decl zfn TFn2;
    use zfn TNat::Add as NatAdd;
    use zfn TNat::Sub as NatSub;

    /// Local binary addition wrapper attached to `TFn2`.
    zfn AddFn<X: TNat::Value, Y: TNat::Value>: TNat::Value {
        NatAdd<X, Y>
    }

    /// Local binary subtraction wrapper attached to `TFn2`.
    zfn SubFn<X: TNat::Value, Y: TNat::Value>: TNat::Value {
        NatSub<X, Y>
    }

    impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for AddFn<X, Y>;
    impl zfn TFn2 { A = TNat::AsType, B = TNat::AsType, C = TNat::AsType } for SubFn<X, Y>;
}

#[test]
fn combinators_bool_fin_fold() {
    assert_defeq::<TBool::Xor<TBool::True, TBool::False>, TBool::True>();
    assert_defeq::<TBool::Xor<TBool::True, TBool::True>, TBool::False>();
    assert_defeq::<TBool::EqBool<TBool::False, TBool::False>, TBool::True>();
    assert_defeq::<TBool::EqBool<TBool::True, TBool::False>, TBool::False>();

    type I2 = TFin::lit!(2 below 5);
    assert_defeq::<TFin::ToNat<I2>, TNat::lit!(2)>();
    type I2Wide = TFin::Weaken<I2>;
    assert_eq!(TFin::to_usize::<I2Wide>(), 2);
    assert_eq!(TFin::bound::<Eval<I2Wide>>(), 6);

    type AddLam = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, AddFn__Lambda>;
    type SubLam = TFn2::Lambda<TNat::AsType, TNat::AsType, TNat::AsType, SubFn__Lambda>;

    type Nums = TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
    type SumList = TList::Foldl<TNat::AsType, Nums, TNat::AsType, AddLam, TNat::lit!(10)>;
    assert_defeq::<SumList, TNat::lit!(16)>();

    type SubLeft = TList::Foldl<
        TNat::AsType,
        TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)],
        TNat::AsType,
        SubLam,
        TNat::lit!(10),
    >;
    assert_defeq::<SubLeft, TNat::lit!(5)>();

    type SubRight = TList::Foldr<
        TNat::AsType,
        TList::lit![TNat::AsType; TNat::lit!(10), TNat::lit!(6)],
        TNat::AsType,
        SubLam,
        TNat::lit!(2),
    >;
    assert_defeq::<SubRight, TNat::lit!(6)>();

    type VNums = TVec::lit![TNat::AsType; TNat::lit!(4), TNat::lit!(5), TNat::lit!(6)];
    type SumVecL = TVec::Foldl<TNat::AsType, VNums, TNat::AsType, AddLam, TNat::Zero>;
    type SumVecR = TVec::Foldr<TNat::AsType, VNums, TNat::AsType, AddLam, TNat::Zero>;
    assert_defeq::<SumVecL, TNat::lit!(15)>();
    assert_defeq::<SumVecR, TNat::lit!(15)>();
}

#[test]
fn tstr_literals_ops_and_utf8_reification() {
    type Empty = TStr::lit!("");
    type Hello = TStr::lit!("hello");
    type World = TStr::lit!(", du-t3!");
    type Greeting = TStr::Concat<Hello, World>;
    type Unicode = TStr::lit!("caf\u{00E9}\n");

    assert_defeq::<TStr::IsEmpty<Empty>, TBool::True>();
    assert_defeq::<TStr::IsEmpty<Hello>, TBool::False>();
    assert_defeq::<TStr::Len<Hello>, TNat::lit!(5)>();
    assert_defeq::<TStr::Len<Greeting>, TNat::lit!(13)>();
    assert_defeq::<TStr::Eq<Greeting, TStr::lit!("hello, du-t3!")>, TBool::True>();
    assert_defeq::<TStr::Eq<Hello, World>, TBool::False>();
    assert_defeq::<TStr::StartsWith<Greeting, Hello>, TBool::True>();
    assert_defeq::<TStr::StartsWith<Greeting, World>, TBool::False>();
    assert_defeq::<TStr::Reverse<TStr::lit!("abcd")>, TStr::lit!("dcba")>();

    const S_GREET: &str = TStr::to_str::<Greeting>();
    const S_UNI: &str = TStr::to_str::<Unicode>();
    const B_HI: &[u8] = TStr::to_bytes::<Hello>();
    assert_eq!(S_GREET, "hello, du-t3!");
    assert_eq!(S_UNI, "caf\u{00E9}\n");
    assert_eq!(B_HI, b"hello");

    type ByteA = TByte::Byte<t_uint::lit!(0x4 as u4), t_uint::lit!(0x1 as u4)>;
    const BA: u8 = TByte::to_u8::<ByteA>();
    assert_eq!(BA, b'A');
}

#[test]
fn radix_domains_and_binary_bigint_arith() {
    type A = TNNBin::lit!(12_345);
    type B = TNNBin::lit!(6_789);
    type SumNN = TNNBin::Add<A, B>;
    type ProdNN = TNNBin::Mul<TNNBin::lit!(345), TNNBin::lit!(678)>;

    const A_U: u128 = TNNBin::to_u128::<A>();
    const B_U: u128 = TNNBin::to_u128::<B>();
    const SUM_U: u128 = TNNBin::to_u128::<SumNN>();
    const PROD_U: u128 = TNNBin::to_u128::<ProdNN>();

    assert_eq!(BigUint::from(SUM_U), BigUint::from(A_U) + BigUint::from(B_U));
    assert_eq!(
        BigUint::from(PROD_U),
        BigUint::from(345u128) * BigUint::from(678u128)
    );
    assert_defeq::<TNNBin::Cmp<A, B>, TOrdering::Greater>();

    type SA = TBin::lit!(-4_200);
    type SB = TBin::lit!(1_337);
    type SAdd = TBin::Add<SA, SB>;
    type SSub = TBin::Sub<SA, SB>;
    type SMul = TBin::Mul<TBin::lit!(-420), TBin::lit!(133)>;
    const S_ADD: i128 = TBin::to_i128::<SAdd>();
    const S_SUB: i128 = TBin::to_i128::<SSub>();
    const S_MUL: i128 = TBin::to_i128::<SMul>();
    assert_eq!(BigInt::from(S_ADD), BigInt::from(-4_200) + BigInt::from(1_337));
    assert_eq!(BigInt::from(S_SUB), BigInt::from(-4_200) - BigInt::from(1_337));
    assert_eq!(BigInt::from(S_MUL), BigInt::from(-420) * BigInt::from(133));
    assert_defeq::<TBin::Cmp<SA, SB>, TOrdering::Less>();
    assert_defeq::<TBin::lit!(-0), TBin::Zero>();

    assert_eq!(TNNBin::to_u128::<TNNBin::lit!(0x1234_5678)>(), 0x1234_5678);
    assert_eq!(TNNOct::to_u128::<TNNOct::lit!(0o755_123)>(), 0o755_123);
    assert_eq!(TOct::to_i128::<TOct::Negate<TOct::lit!(0o755)>>(), -0o755);
    assert_eq!(TNNDec::to_u128::<TNNDec::lit!(123_456_789_012)>(), 123_456_789_012);
    assert_eq!(TDec::to_i128::<TDec::lit!(-9_876_543)>(), -9_876_543);
    assert_eq!(TNNHex::to_u128::<TNNHex::lit!(0xCAFE_BABE_DEAD_BEEF)>(), 0xCAFE_BABE_DEAD_BEEF);
    assert_eq!(THex::to_i128::<THex::lit!(-0x1234_ABCD)>(), -0x1234_ABCD);
}

#[test]
fn t_uint_unified_lit_macro() {
    assert_defeq::<t_uint::lit!(0b1010 as u4), TNibble::lit!(0xA)>();
    assert_defeq::<t_uint::lit!(0xFA as u8), TUint8::lit!(0xFA)>();
    assert_defeq::<t_uint::lit!(0xCAFE as u16), TUint16::lit!(0xCAFE)>();
    assert_defeq::<t_uint::lit!(0xDEAD_BEEF as u32), TUint32::lit!(0xDEAD_BEEF)>();
    assert_defeq::<t_uint::lit!(42 as u64), TUint64::lit!(42)>();
    assert_defeq::<t_uint::lit!(123_456_789 as u128), TUint128::lit!(123_456_789)>();
    assert_defeq::<t_uint::lit!(0xFF as u256), TUint256::lit!(0xFF)>();
    assert_defeq::<t_uint::lit!(0xFF as u512), TUint512::lit!(0xFF)>();
    assert_defeq::<t_uint::lit!(0xFF as u1024), TUint1024::lit!(0xFF)>();
    assert_defeq::<t_uint::lit!(0xFF as u2048), TUint2048::lit!(0xFF)>();
    assert_defeq::<t_uint::lit!(0xFF as u4096), TUint4096::lit!(0xFF)>();
}

#[test]
fn fixed_uint_8_through_256_vs_num_bigint() {
    type NProd = TNibble::Mul<t_uint::lit!(0xF as u4), t_uint::lit!(0xE as u4)>;
    assert_eq!(
        reify::<u8, TMulNibble::Hi<NProd>>() * 16 + reify::<u8, TMulNibble::Lo<NProd>>(),
        15 * 14
    );
    assert_eq!(
        reify::<u8, TNibble::BitXor<t_uint::lit!(0xA as u4), t_uint::lit!(0xC as u4)>>(),
        0x6
    );
    assert_eq!(reify::<u8, TNibble::BitNot<t_uint::lit!(0x5 as u4)>>(), 0xA);

    type A8 = t_uint::lit!(0xFA as u8);
    type B8 = t_uint::lit!(0xD7 as u8);
    const P8: u16 = reify::<u16, TUint8::Mul<A8, B8>>();
    assert_eq!(P8, 0xFAu16 * 0xD7u16);
    assert_eq!(reify::<bool, TAdd8::Carry<TUint8::AddWithCarry<A8, B8, TBool::False>>>(), true);
    assert_eq!(reify::<bool, TSub8::Borrow<TUint8::SubWithBorrow<B8, A8, TBool::False>>>(), true);

    type A16 = t_uint::lit!(0xFAD7 as u16);
    type B16 = t_uint::lit!(0x9CE5 as u16);
    const P16: u32 = reify::<u32, TUint16::Mul<A16, B16>>();
    assert_eq!(P16, 0xFAD7u32 * 0x9CE5u32);
    assert_eq!(reify::<u16, TAdd16::Val<TUint16::AddWithCarry<A16, B16, TBool::False>>>(), 0xFAD7u16.wrapping_add(0x9CE5));
    assert_eq!(reify::<u16, TSub16::Val<TUint16::SubWithBorrow<A16, B16, TBool::False>>>(), 0xFAD7u16 - 0x9CE5);

    type A32 = t_uint::lit!(0xDEAD_BEEF as u32);
    type B32 = t_uint::lit!(0xCAFE_BABE as u32);
    const P32: u64 = reify::<u64, TUint32::Mul<A32, B32>>();
    assert_eq!(P32, 0xDEAD_BEEFu64 * 0xCAFE_BABEu64);
    assert_eq!(reify::<u32, TAdd32::Val<TUint32::AddWithCarry<A32, B32, TBool::False>>>(), 0xDEAD_BEEFu32.wrapping_add(0xCAFE_BABE));
    assert_eq!(reify::<u32, TSub32::Val<TUint32::SubWithBorrow<A32, B32, TBool::False>>>(), 0xDEAD_BEEFu32 - 0xCAFE_BABE);

    type A64 = t_uint::lit!(0xFEDC_BA98_7654_3210 as u64);
    type B64 = t_uint::lit!(0x0123_4567_89AB_CDEF as u64);
    const P64: u128 = reify::<u128, TUint64::Mul<A64, B64>>();
    assert_eq!(P64, 0xFEDC_BA98_7654_3210u128 * 0x0123_4567_89AB_CDEFu128);
    assert_eq!(reify::<Ordering, TUint64::Cmp<A64, B64>>(), Ordering::Greater);
    assert_eq!(reify::<u64, TAdd64::Val<TUint64::AddWithCarry<A64, B64, TBool::False>>>(), 0xFEDC_BA98_7654_3210u64.wrapping_add(0x0123_4567_89AB_CDEF));
    assert_eq!(reify::<u64, TSub64::Val<TUint64::SubWithBorrow<A64, B64, TBool::False>>>(), 0xFEDC_BA98_7654_3210u64 - 0x0123_4567_89AB_CDEF);

    type A128 = t_uint::lit!(0xFAD7_9CE5_3F71_A95E_1234_5678_9ABC_DEF0 as u128);
    type B128 = t_uint::lit!(0x8877_6655_4433_2211_FEDC_BA98_7654_321F as u128);
    const A128_V: u128 = reify::<u128, A128>();
    const B128_V: u128 = reify::<u128, B128>();
    const P128: [u64; 4] = reify::<[u64; 4], TUint128::Mul<A128, B128>>();
    const P128_HEX: &str = to_hex::<TUint128::Mul<A128, B128>>();
    let expected128 = BigUint::from(A128_V) * BigUint::from(B128_V);
    assert_eq!(big_from_limbs(&P128), expected128);
    assert_eq!(P128_HEX, format!("{expected128:064x}"));
    assert_eq!(
        reify::<u128, TAdd128::Val<TUint128::AddWithCarry<A128, B128, TBool::False>>>(),
        A128_V.wrapping_add(B128_V)
    );
    assert_eq!(
        reify::<u128, TSub128::Val<TUint128::SubWithBorrow<A128, B128, TBool::False>>>(),
        A128_V.wrapping_sub(B128_V)
    );

    type A256 = t_uint::lit!(0xDEAD_BEEF_CAFE_BABE_0123_4567_89AB_CDEF_FEDC_BA98_7654_3210_1122_3344_5566_7788 as u256);
    type B256 = t_uint::lit!(0x9988_7766_5544_3322_1100_FFEE_DDCC_BBAA_AAAA_BBBB_CCCC_DDDD_EEEE_FFFF_1357_9BDF as u256);
    const A256_L: [u64; 4] = reify::<[u64; 4], A256>();
    const B256_L: [u64; 4] = reify::<[u64; 4], B256>();
    const P256_L: [u64; 8] = reify::<[u64; 8], TUint256::Mul<A256, B256>>();
    const P256_HEX: &str = to_hex::<TUint256::Mul<A256, B256>>();
    const ADD256_L: [u64; 4] = reify::<[u64; 4], TAdd256::Val<TUint256::AddWithCarry<A256, B256, TBool::False>>>();
    const ADD256_C: bool = reify::<bool, TAdd256::Carry<TUint256::AddWithCarry<A256, B256, TBool::False>>>();
    const SUB256_L: [u64; 4] = reify::<[u64; 4], TSub256::Val<TUint256::SubWithBorrow<A256, B256, TBool::False>>>();
    const SUB256_B: bool = reify::<bool, TSub256::Borrow<TUint256::SubWithBorrow<A256, B256, TBool::False>>>();

    let a256 = big_from_limbs(&A256_L);
    let b256 = big_from_limbs(&B256_L);
    let prod256 = &a256 * &b256;
    assert_eq!(big_from_limbs(&P256_L), prod256);
    assert_eq!(P256_HEX, format!("{prod256:0128x}"));

    let mod256 = BigUint::from(1u8) << 256;
    let sum256 = &a256 + &b256;
    assert_eq!(big_from_limbs(&ADD256_L), &sum256 % &mod256);
    assert_eq!(ADD256_C, sum256 >= mod256);
    assert_eq!(big_from_limbs(&SUB256_L), &a256 - &b256);
    assert!(!SUB256_B);
}

#[test]
fn fixed_uint_2048_mul_to_4096_and_4096_arith_vs_num_bigint() {
    type A2048 = t_uint::lit!(
        0x0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_DEAD_BEEF_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_CAFE_BABE
        as u2048
    );
    type B2048 = t_uint::lit!(
        0x0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_FEDC_BA98_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_1234_5678
        as u2048
    );

    const A_LIMBS: [u64; 32] = reify::<[u64; 32], A2048>();
    const B_LIMBS: [u64; 32] = reify::<[u64; 32], B2048>();
    type Prod4096 = TUint2048::Mul<A2048, B2048>;
    const P_LIMBS: [u64; 64] = reify::<[u64; 64], Prod4096>();
    const P_HEX: &str = to_hex::<Prod4096>();

    let a = big_from_limbs(&A_LIMBS);
    let b = big_from_limbs(&B_LIMBS);
    let expected = &a * &b;
    assert_eq!(big_from_limbs(&P_LIMBS), expected);
    assert_eq!(P_HEX, format!("{expected:01024x}"));

    type X4096 = t_uint::lit!(
        0xDEAD_BEEF_CAFE_BABE_0123_4567_89AB_CDEF_FEDC_BA98_7654_3210_1122_3344_5566_7788_AAAA_BBBB_CCCC_DDDD_EEEE_FFFF_0000_1111_2222_3333_4444_5555_6666_7777_8888_9999
        as u4096
    );
    type One4096 = t_uint::lit!(1 as u4096);
    const X4096_LIMBS: [u64; 64] = reify::<[u64; 64], X4096>();
    let x4096 = big_from_limbs(&X4096_LIMBS);
    type PlusOne = TUint4096::AddWithCarry<X4096, One4096, TBool::False>;
    const PLUS_LIMBS: [u64; 64] = reify::<[u64; 64], TAdd4096::Val<PlusOne>>();
    const PLUS_CARRY: bool = reify::<bool, TAdd4096::Carry<PlusOne>>();
    assert_eq!(big_from_limbs(&PLUS_LIMBS), &x4096 + BigUint::from(1u8));
    assert!(!PLUS_CARRY);

    type MinusOne = TUint4096::SubWithBorrow<X4096, One4096, TBool::False>;
    const MINUS_LIMBS: [u64; 64] = reify::<[u64; 64], TSub4096::Val<MinusOne>>();
    const MINUS_BORROW: bool = reify::<bool, TSub4096::Borrow<MinusOne>>();
    assert_eq!(big_from_limbs(&MINUS_LIMBS), &x4096 - BigUint::from(1u8));
    assert!(!MINUS_BORROW);
    assert_eq!(reify::<Ordering, TUint4096::Cmp<X4096, One4096>>(), Ordering::Greater);
}

#[test]
fn fixed_uint_512_and_1024_mul_vs_num_bigint() {
    type A512 = t_uint::lit!(
        0x0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_DEAD_BEEF_CAFE_BABE_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0123_4567_89AB_CDEF
        as u512
    );
    type B512 = t_uint::lit!(
        0x0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_FEDC_BA98_7654_3210_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_AAAA_BBBB_CCCC_DDDD
        as u512
    );
    const A512_L: [u64; 8] = reify::<[u64; 8], A512>();
    const B512_L: [u64; 8] = reify::<[u64; 8], B512>();
    const P1024_L: [u64; 16] = reify::<[u64; 16], TUint512::Mul<A512, B512>>();
    assert_eq!(big_from_limbs(&P1024_L), big_from_limbs(&A512_L) * big_from_limbs(&B512_L));

    type A1024 = t_uint::lit!(
        0x0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0001_0002_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_FFFF_FFFE
        as u1024
    );
    type B1024 = t_uint::lit!(
        0x0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0003_0004_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_0000_1234_5678
        as u1024
    );
    const A1024_L: [u64; 16] = reify::<[u64; 16], A1024>();
    const B1024_L: [u64; 16] = reify::<[u64; 16], B1024>();
    const P2048_L: [u64; 32] = reify::<[u64; 32], TUint1024::Mul<A1024, B1024>>();
    assert_eq!(big_from_limbs(&P2048_L), big_from_limbs(&A1024_L) * big_from_limbs(&B1024_L));
}
