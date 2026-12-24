//! Cross-module packet sizing, codecs, and exact-length buffers.

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::{TNat, TVec};

use crate::codec::FieldTag;

du_t3::program! {
    use zenum crate::codec::FieldTag as _;
    use zstruct crate::codec::FieldCodec;
    use zfn crate::codec::CodecFor;
    use zfn crate::codec::FieldTag::ByteSize as _;
    use zfn TNat::Add as _;

    /// Total encoded byte width of schema `S`.
    zfn PacketBytes<S: TVec::Value<FieldTag::AsType>>: TNat::Value {
        use TVec::intro::*;
        match S as TVec::Value<FieldTag::AsType, N: TNat::Value = S::N> {
            VNil<FieldTag::AsType> => TNat::Zero,
            VCons<FieldTag::AsType, Head: FieldTag::Value, Tail: TVec::Value<FieldTag::AsType>> =>
                TNat::Add<FieldTag::ByteSize<Head>, PacketBytes<Tail>>,
        }
    }

    /// Return the compile-time byte size of schema `S` at runtime.
    pub fn packet_byte_len<S: TVec::Value<FieldTag::AsType>>() -> usize
    where
        PacketBytes<S>: TNat::Value,
        Eval<PacketBytes<S>>: TNat::Reify,
    {
        TNat::to_usize::<PacketBytes<S>>()
    }

    /// Return the runtime alignment of tag `K` via `CodecFor<K>`.
    pub fn alignment_of<K: FieldTag::Value>() -> usize
    where
        CodecFor<K>: FieldCodec::Value,
    {
        <CodecFor<K> as FieldCodec::Value>::ALIGN
    }

    /// Verify at compile time that `WireBuf<BufLen>` matches `PacketBytes<S>` exactly.
    ///
    /// Passing a buffer of the wrong byte width fails to compile:
    /// ```compile_fail
    /// use du_t3::std::{TNat, TVec};
    /// use du_t3_ds_t3_fix_lifetimes_pi::{FieldTag, WireBuf, check_buf_for_schema};
    /// type Schema = TVec::lit![FieldTag::AsType; FieldTag::tag!(u32), FieldTag::tag!(u8)];
    /// type Wrong = WireBuf<TNat::lit!(4)>;
    /// let wrong = Wrong::zeroed();
    /// let _ = check_buf_for_schema::<Schema, _>(&wrong);
    /// ```
    pub fn check_buf_for_schema<S: TVec::Value<FieldTag::AsType>, BufLen: TNat::Value>(
        buf: &WireBuf<BufLen>,
    ) -> &[u8]
    where
        PacketBytes<S>: TNat::Value,
        BufLen := PacketBytes<S>,
    {
        buf.as_bytes()
    }
}

/// Exact-length binary packet buffer whose byte length `N` is a `TNat::Value`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireBuf<N: TNat::Value> {
    bytes: Vec<u8>,
    _marker: PhantomData<fn() -> N>,
}

impl<N: TNat::Value> WireBuf<N> {
    /// Allocate a zeroed buffer of exact length `N`.
    pub fn zeroed() -> Self
    where
        Eval<N>: TNat::Reify,
    {
        Self {
            bytes: vec![0u8; TNat::to_usize::<N>()],
            _marker: PhantomData,
        }
    }

    /// Borrow the encoded bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Mutably borrow the encoded bytes.
    pub fn as_bytes_mut(&mut self) -> &mut [u8] {
        &mut self.bytes
    }
}