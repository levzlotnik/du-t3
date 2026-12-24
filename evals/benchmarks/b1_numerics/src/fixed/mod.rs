//! Fixed-width unsigned integer doubling tower (`TUint8`..`TUint2048`).

pub mod literals;
pub mod reify;
pub mod tower;

pub use literals::{U8, U16, U32, U64, U128, U256, U512, U1024, U2048};
pub use tower::{
    TAdd8, TAdd16, TAdd32, TAdd64, TAdd128, TAdd256, TAdd512, TAdd1024, TSub8, TSub16, TSub32,
    TSub64, TSub128, TSub256, TSub512, TSub1024, TUint8, TUint16, TUint32, TUint64, TUint128,
    TUint256, TUint512, TUint1024, TUint2048,
};
