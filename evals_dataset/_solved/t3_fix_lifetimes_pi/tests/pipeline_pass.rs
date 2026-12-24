//! Integration tests for the lifetimes/Pi bug-fix suite.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};
use du_t3_ds_t3_fix_lifetimes_pi::*;

type Schema = TVec::lit![
    FieldTag::AsType;
    FieldTag::tag!(u8),
    FieldTag::tag!(u16),
    FieldTag::tag!(u32),
    FieldTag::tag!(flag),
];
type WidePred = TagPred::Lambda<IsWideTag__Lambda>;
type WidenFn = TagTransform::Lambda<WidenTag__Lambda>;
type Widened = TransformSchema<WidenFn, Schema>;
type ExpectedWidened = TVec::lit![
    FieldTag::AsType;
    FieldTag::tag!(u16),
    FieldTag::tag!(u32),
    FieldTag::tag!(u32),
    FieldTag::tag!(flag),
];

#[test]
fn borrowed_views_keep_their_lifetime() {
    let bytes = [1u8, 2, 3, 4];
    let view = make_view(&bytes, "demo");
    assert_eq!(view_len(&view), 4);
    assert_eq!(view_label(&view), "demo");
    let dyn_view: &dyn SliceView::AsDynTrait<'_> = &view;
    assert_eq!(dyn_view.data(), &[1u8, 2, 3, 4]);
}

#[test]
fn packet_sizes_and_codecs() {
    assert_defeq::<PacketBytes<Schema>, TNat::lit!(8)>();
    assert_eq!(packet_byte_len::<Schema>(), 8);
    assert_eq!(alignment_of::<FieldTag::U8>(), 1);
    assert_eq!(alignment_of::<FieldTag::Flag>(), 1);
    assert_eq!(alignment_of::<FieldTag::U16>(), 2);
    assert_eq!(alignment_of::<FieldTag::U32>(), 4);

    let mut buf = WireBuf::<TNat::lit!(8)>::zeroed();
    <Eval<CodecFor<FieldTag::U8>> as FieldCodec::Value>::encode_one(
        &0xAB,
        &mut buf.as_bytes_mut()[0..1],
    );
    <Eval<CodecFor<FieldTag::U16>> as FieldCodec::Value>::encode_one(
        &0x1234,
        &mut buf.as_bytes_mut()[1..3],
    );
    <Eval<CodecFor<FieldTag::U32>> as FieldCodec::Value>::encode_one(
        &0xDEAD_BEEF,
        &mut buf.as_bytes_mut()[3..7],
    );
    <Eval<CodecFor<FieldTag::Flag>> as FieldCodec::Value>::encode_one(
        &true,
        &mut buf.as_bytes_mut()[7..8],
    );
    let verified = check_buf_for_schema::<Schema, _>(&buf);
    assert_eq!(verified.len(), 8);
    assert_eq!(
        <Eval<CodecFor<FieldTag::U16>> as FieldCodec::Value>::decode_one(&verified[1..3]),
        0x1234
    );
}

#[test]
fn pi_policies_transform_schemas() {
    assert_defeq::<CountMatching<WidePred, Schema>, TNat::lit!(1)>();
    assert_defeq::<Widened, ExpectedWidened>();
    assert_defeq::<CountMatching<WidePred, Widened>, TNat::lit!(2)>();
    assert_defeq::<PacketBytes<Widened>, TNat::lit!(11)>();
    assert_defeq::<TBool::Not<TBool::False>, TBool::True>();
}