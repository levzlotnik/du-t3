//! Wire field tags (`FieldTag`) and GAT-enabled codec records (`FieldCodec`).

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
            (u8) => { $crate::wire::FieldTag::U8 };
            (u16) => { $crate::wire::FieldTag::U16 };
            (u32) => { $crate::wire::FieldTag::U32 };
            (flag) => { $crate::wire::FieldTag::Flag };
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
        type Batch<A>;
        const ALIGN: usize = 1;
        fn encode_one(v: &Self::ValueTy, out: &mut [u8]);
        fn decode_one(inp: &[u8]) -> Self::ValueTy;
    }
}
