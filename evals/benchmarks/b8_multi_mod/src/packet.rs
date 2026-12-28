//! Exact-length packet buffer and runtime codec helpers.
//!
//! Task: implement `packet_byte_len`, `check_buf_for_schema`, and
//! `alignment_of` using `du_t3::program!` with `use ... is zfn` / `extern ... is zfn` and pure
//! `::Value` / `:=` bounds.

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::{TNat, TVec};

use crate::wire::FieldTag;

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

/// Return the compile-time byte size of schema `S` at runtime.
pub fn packet_byte_len<S: TVec::Value<FieldTag::AsType>>() -> usize {
    todo!("bound PacketBytes<S> and reify to usize")
}

/// Verify at compile time that `WireBuf<BufLen>` matches `PacketBytes<S>` exactly.
///
/// Passing a buffer of the wrong byte width fails to compile:
/// ```compile_fail
/// use du_t3::std::{TNat, TVec};
/// use du_t3_eval_b8_multi_mod::{check_buf_for_schema, FieldTag, WireBuf};
/// type Schema = TVec::lit![FieldTag::AsType; FieldTag::tag!(u32), FieldTag::tag!(u8)];
/// let wrong = WireBuf::<TNat::lit!(4)>::zeroed();
/// let _ = check_buf_for_schema::<Schema, _>(&wrong);
/// ```
pub fn check_buf_for_schema<S: TVec::Value<FieldTag::AsType>, BufLen: TNat::Value>(
    _buf: &WireBuf<BufLen>,
) -> &[u8] {
    todo!("require BufLen := PacketBytes<S> and return buf.as_bytes()")
}

/// Return the runtime alignment of tag `K` via `CodecFor<K>`.
pub fn alignment_of<K: FieldTag::Value>() -> usize {
    todo!("bound CodecFor<K>: FieldCodec::Value and project ::ALIGN")
}
