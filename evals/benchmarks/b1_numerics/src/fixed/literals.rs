//! Constructor `zfn` helpers (`U8`, `U16`, …, `U2048`) for building fixed-width
//! type-level integers ergonomically from halves or hex nibbles.

du_t3::setup!();

use crate::fixed::tower::{
    TUint8, TUint16, TUint32, TUint64, TUint128, TUint256, TUint512, TUint1024, TUint2048,
};
use crate::nibble::TNibble;

du_t3::program! {
    use zenum TNibble;
    use zstruct TUint8;
    use zstruct TUint16;
    use zstruct TUint32;
    use zstruct TUint64;
    use zstruct TUint128;
    use zstruct TUint256;
    use zstruct TUint512;
    use zstruct TUint1024;
    use zstruct TUint2048;

    /// Construct a `TUint8` from high and low nibbles.
    zfn U8<Hi: TNibble::Value, Lo: TNibble::Value>: TUint8::Value {
        TUint8::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint16` from high and low `TUint8` halves.
    zfn U16<Hi: TUint8::Value, Lo: TUint8::Value>: TUint16::Value {
        TUint16::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint32` from high and low `TUint16` halves.
    zfn U32<Hi: TUint16::Value, Lo: TUint16::Value>: TUint32::Value {
        TUint32::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint64` from high and low `TUint32` halves.
    zfn U64<Hi: TUint32::Value, Lo: TUint32::Value>: TUint64::Value {
        TUint64::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint128` from high and low `TUint64` halves.
    zfn U128<Hi: TUint64::Value, Lo: TUint64::Value>: TUint128::Value {
        TUint128::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint256` from high and low `TUint128` halves.
    zfn U256<Hi: TUint128::Value, Lo: TUint128::Value>: TUint256::Value {
        TUint256::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint512` from high and low `TUint256` halves.
    zfn U512<Hi: TUint256::Value, Lo: TUint256::Value>: TUint512::Value {
        TUint512::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint1024` from high and low `TUint512` halves.
    zfn U1024<Hi: TUint512::Value, Lo: TUint512::Value>: TUint1024::Value {
        TUint1024::Value { type Hi = Hi; type Lo = Lo; }
    }

    /// Construct a `TUint2048` from high and low `TUint1024` halves.
    zfn U2048<Hi: TUint1024::Value, Lo: TUint1024::Value>: TUint2048::Value {
        TUint2048::Value { type Hi = Hi; type Lo = Lo; }
    }
}
