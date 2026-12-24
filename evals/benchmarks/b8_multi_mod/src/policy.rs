//! Higher-order `decl zfn` schema validation & transformation policies.
//!
//! Task: declare `TagPred` and `TagTransform` Pi signatures and implement
//! `CountMatching` and `TransformSchema` over `TVec<FieldTag::AsType>`.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

use crate::wire::FieldTag;

du_t3::program! {
    use zenum crate::wire::FieldTag as _;

    /// First-class predicate over a `FieldTag`.
    decl zfn TagPred {} <K: FieldTag::Value> -> TBool::Value;

    /// First-class transformation over a `FieldTag`.
    decl zfn TagTransform {} <K: FieldTag::Value> -> FieldTag::Value;

    /// Count how many fields in schema `S` satisfy predicate `P`.
    zfn CountMatching<P: TagPred::Value, S: TVec::Value<FieldTag::AsType>>: TNat::Value {
        ?count_matching
    }

    /// Map a `TagTransform` across every field in schema `S`, preserving length `S::N`.
    zfn TransformSchema<
        F: TagTransform::Value,
        S: TVec::Value<FieldTag::AsType>,
    >: TVec::Value<FieldTag::AsType, N = S::N> {
        ?transform_schema
    }
}
