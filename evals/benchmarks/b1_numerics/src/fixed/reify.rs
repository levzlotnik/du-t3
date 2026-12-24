//! Compile-time reification (`Reify<T>`) and `&'static str` hexadecimal
//! reification (`ReifyHex<MAX>`) for the fixed-width doubling tower
//! (`TUint8`..`TUint2048`).

use du_t3::{Eval, HasEval};

use crate::fixed::tower::{
    TUint8, TUint16, TUint32, TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048,
};
use crate::reify::{Reify, ReifyHex, concat_hex};

/// Concatenate two little-endian `u64` limb arrays (`lo` first, then `hi`).
pub const fn concat_limbs<const HALF: usize, const FULL: usize>(
    lo: [u64; HALF],
    hi: [u64; HALF],
) -> [u64; FULL] {
    let mut out = [0u64; FULL];
    let mut i = 0;
    while i < HALF {
        out[i] = lo[i];
        out[HALF + i] = hi[i];
        i += 1;
    }
    out
}

impl<I: TUint8::Interface> Reify<u8> for TUint8::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u8>,
    Eval<I::Lo>: Reify<u8>,
{
    const VALUE: u8 = (<Eval<I::Hi> as Reify<u8>>::VALUE << 4) | <Eval<I::Lo> as Reify<u8>>::VALUE;
}

impl<I: TUint16::Interface> Reify<u16> for TUint16::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u8>,
    Eval<I::Lo>: Reify<u8>,
{
    const VALUE: u16 = ((<Eval<I::Hi> as Reify<u8>>::VALUE as u16) << 8)
        | (<Eval<I::Lo> as Reify<u8>>::VALUE as u16);
}

impl<I: TUint32::Interface> Reify<u32> for TUint32::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u16>,
    Eval<I::Lo>: Reify<u16>,
{
    const VALUE: u32 = ((<Eval<I::Hi> as Reify<u16>>::VALUE as u32) << 16)
        | (<Eval<I::Lo> as Reify<u16>>::VALUE as u32);
}

impl<I: TUint64::Interface> Reify<u64> for TUint64::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u32>,
    Eval<I::Lo>: Reify<u32>,
{
    const VALUE: u64 = ((<Eval<I::Hi> as Reify<u32>>::VALUE as u64) << 32)
        | (<Eval<I::Lo> as Reify<u32>>::VALUE as u64);
}

impl<I: TUint128::Interface> Reify<u128> for TUint128::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u64>,
    Eval<I::Lo>: Reify<u64>,
{
    const VALUE: u128 = ((<Eval<I::Hi> as Reify<u64>>::VALUE as u128) << 64)
        | (<Eval<I::Lo> as Reify<u64>>::VALUE as u128);
}

impl<I: TUint256::Interface> Reify<[u64; 4]> for TUint256::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<u128>,
    Eval<I::Lo>: Reify<u128>,
{
    const VALUE: [u64; 4] = [
        <Eval<I::Lo> as Reify<u128>>::VALUE as u64,
        (<Eval<I::Lo> as Reify<u128>>::VALUE >> 64) as u64,
        <Eval<I::Hi> as Reify<u128>>::VALUE as u64,
        (<Eval<I::Hi> as Reify<u128>>::VALUE >> 64) as u64,
    ];
}

impl<I: TUint512::Interface> Reify<[u64; 8]> for TUint512::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<[u64; 4]>,
    Eval<I::Lo>: Reify<[u64; 4]>,
{
    const VALUE: [u64; 8] = concat_limbs::<4, 8>(
        <Eval<I::Lo> as Reify<[u64; 4]>>::VALUE,
        <Eval<I::Hi> as Reify<[u64; 4]>>::VALUE,
    );
}

impl<I: TUint1024::Interface> Reify<[u64; 16]> for TUint1024::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<[u64; 8]>,
    Eval<I::Lo>: Reify<[u64; 8]>,
{
    const VALUE: [u64; 16] = concat_limbs::<8, 16>(
        <Eval<I::Lo> as Reify<[u64; 8]>>::VALUE,
        <Eval<I::Hi> as Reify<[u64; 8]>>::VALUE,
    );
}

impl<I: TUint2048::Interface> Reify<[u64; 32]> for TUint2048::Data<I>
where
    I::Hi: HasEval,
    I::Lo: HasEval,
    Eval<I::Hi>: Reify<[u64; 16]>,
    Eval<I::Lo>: Reify<[u64; 16]>,
{
    const VALUE: [u64; 32] = concat_limbs::<16, 32>(
        <Eval<I::Lo> as Reify<[u64; 16]>>::VALUE,
        <Eval<I::Hi> as Reify<[u64; 16]>>::VALUE,
    );
}

macro_rules! impl_reify_hex_pair {
    ($($Dom:ident),* $(,)?) => {
        $(
            impl<const MAX: usize, I: $Dom::Interface> ReifyHex<MAX> for $Dom::Data<I>
            where
                I::Hi: HasEval,
                I::Lo: HasEval,
                Eval<I::Hi>: ReifyHex<MAX>,
                Eval<I::Lo>: ReifyHex<MAX>,
            {
                const HEX_BUF: ([u8; MAX], usize) = concat_hex(
                    <Eval<I::Hi> as ReifyHex<MAX>>::HEX_BUF,
                    <Eval<I::Lo> as ReifyHex<MAX>>::HEX_BUF,
                );
            }
        )*
    };
}

impl_reify_hex_pair!(
    TUint8, TUint16, TUint32, TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048,
);
