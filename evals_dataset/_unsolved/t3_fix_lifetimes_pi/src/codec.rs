//! Field tags and GAT-enabled codec records.

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Supported fixed-width binary field kinds.
    zenum FieldTag {
        U8,
        U16,
        U32,
        Flag,
    }

    impl zenum FieldTag {
        /// Cross-crate tag literal helper.
        pub macro_rules! tag {
            (u8) => { $crate::codec::FieldTag::U8 };
            (u16) => { $crate::codec::FieldTag::U16 };
            (u32) => { $crate::codec::FieldTag::U32 };
            (flag) => { $crate::codec::FieldTag::Flag };
        }

        /// Fixed encoded byte width of one field of this tag.
        zfn ByteSize<Self>: TNat::Value {
            use FieldTag::intro::*;
            match Self {
                U8 => TNat::lit!(1),
                U16 => TNat::lit!(2),
                U32 => TNat::lit!(4),
                Flag => TNat::lit!(1),
            }
        }
    }

    /// Dependent codec record carrying a GAT, default alignment, and encode/decode ops.
    zstruct FieldCodec {
        type Tag: FieldTag::Value;
        type ValueTy;
        type Batch<A>: AsRef<[A]>;
        const ALIGN: usize = 1;
        fn encode_one(v: &Self::ValueTy, out: &mut [u8]);
        fn decode_one(inp: &[u8]) -> Self::ValueTy;
    }

    /// Construct the [`FieldCodec`] witness for tag `K`.
    zfn CodecFor<K: FieldTag::Value>: FieldCodec::Value {
        use FieldTag::intro::*;
        match K {
            U8 => FieldCodec::Value {
                type Tag = U8;
                type ValueTy = u8;
                type Batch<A> = Option<A>;
                fn encode_one(v: &Self::ValueTy, out: &mut [u8]) {
                    out[0] = *v;
                }
                fn decode_one(inp: &[u8]) -> Self::ValueTy {
                    inp[0]
                }
            },
            U16 => FieldCodec::Value {
                type Tag = U16;
                type ValueTy = u16;
                type Batch<A> = Vec<A>;
                const ALIGN: usize = 3;
                fn encode_one(v: &Self::ValueTy, out: &mut [u8]) {
                    let bytes = v.to_le_bytes();
                    out[0] = bytes[0];
                    out[1] = bytes[1];
                }
                fn decode_one(inp: &[u8]) -> Self::ValueTy {
                    u16::from_le_bytes([inp[0], inp[1]])
                }
            },
            U32 => FieldCodec::Value {
                type Tag = U32;
                type ValueTy = u32;
                type Batch<A> = Vec<A>;
                const ALIGN: usize = 4;
                fn encode_one(v: &Self::ValueTy, out: &mut [u8]) {
                    let bytes = v.to_le_bytes();
                    out[0] = bytes[0];
                    out[1] = bytes[1];
                    out[2] = bytes[2];
                    out[3] = bytes[3];
                }
                fn decode_one(inp: &[u8]) -> Self::ValueTy {
                    u32::from_le_bytes([inp[0], inp[1], inp[2], inp[3]])
                }
            },
            Flag => FieldCodec::Value {
                type Tag = Flag;
                type ValueTy = bool;
                type Batch<A> = Vec<A>;
                fn encode_one(v: &Self::ValueTy, out: &mut [u8]) {
                    out[0] = u8::from(*v);
                }
                fn decode_one(inp: &[u8]) -> Self::ValueTy {
                    inp[0] != 0
                }
            },
        }
    }
}