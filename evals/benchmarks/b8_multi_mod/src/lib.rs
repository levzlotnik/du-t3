//! Tier-2 Eval B8: Multi-module composition (GATs, `decl zfn`, large elim, cross-module `use`).

pub mod codec;
pub mod packet;
pub mod policy;
pub mod wire;

pub use codec::{
    CodecFor, IsWideTag, IsWideTag__Lambda, PacketBytes, TagSort, WidenTag, WidenTag__Lambda,
};
pub use packet::{WireBuf, alignment_of, check_buf_for_schema, packet_byte_len};
pub use policy::{CountMatching, TagPred, TagTransform, TransformSchema};
pub use wire::{FieldCodec, FieldTag};
