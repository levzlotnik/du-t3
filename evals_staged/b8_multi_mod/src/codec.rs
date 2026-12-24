//! Cross-module codecs, large elimination, and Pi policy attachments.
//!
//! Task: import `FieldTag`, `FieldCodec`, `FieldTag::ByteSize`, `TagPred`, and
//! `TagTransform` with kind-tagged `use` inside `du_t3::program!`, then
//! implement:
//! - `TagSort<K: FieldTag::Value>: Type` (large elim: `U8|U16|U32 => TNat::AsType`, `Flag => TBool::AsType`)
//! - `PacketBytes<S: TVec::Value<FieldTag::AsType>>: TNat::Value`
//! - `CodecFor<K: FieldTag::Value>: FieldCodec::Value` (inline struct literals with GAT `type Batch<A> = Vec<A>;`, omitting default `ALIGN` on `U8`/`Flag` and overriding `ALIGN = 2` on `U16`, `4` on `U32`, little-endian encode/decode)
//! - `IsWideTag<K: FieldTag::Value>: TBool::Value` (`U32 => True`, others `False`) + `impl zfn TagPred`
//! - `WidenTag<K: FieldTag::Value>: FieldTag::Value` (`U8 => U16`, `U16 => U32`, `U32 => U32`, `Flag => Flag`) + `impl zfn TagTransform`

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

use crate::policy::{TagPred, TagTransform};
use crate::wire::{FieldCodec, FieldTag};

du_t3::program! {
    /// Large elimination: map each `FieldTag` to its reflected DTT value sort.
    zfn TagSort<K: FieldTag::Value>: Type {
        ?tag_sort
    }

    /// Total encoded byte width of a packet schema `S: TVec<FieldTag>`.
    zfn PacketBytes<S: TVec::Value<FieldTag::AsType>>: TNat::Value {
        ?packet_bytes
    }

    /// Construct the [`FieldCodec`] witness for tag `K`.
    zfn CodecFor<K: FieldTag::Value>: FieldCodec::Value {
        ?codec_for
    }

    /// Predicate: whether a field tag is wide (`U32`).
    zfn IsWideTag<K: FieldTag::Value>: TBool::Value {
        ?is_wide_tag
    }

    /// Transform: widen `U8 -> U16` and `U16 -> U32`, leaving `U32` and `Flag` unchanged.
    zfn WidenTag<K: FieldTag::Value>: FieldTag::Value {
        ?widen_tag
    }
}
