//! Bug-fix suite: borrowed `zstruct` lifetimes, cross-module kind-tagged
//! imports, Pi attachments, GAT/default items, and `:=` where clauses.

pub mod borrow;
pub mod codec;
pub mod pipeline;
pub mod policy;

pub use borrow::{Bytes, SliceView, make_view, view_label, view_len};
pub use codec::{CodecFor, FieldCodec, FieldTag};
pub use pipeline::{
    PacketBytes, WireBuf, alignment_of, check_buf_for_schema, packet_byte_len,
};
pub use policy::{
    CountMatching, IsWideTag, IsWideTag__Lambda, TagPred, TagTransform, TransformSchema,
    WidenTag, WidenTag__Lambda,
};