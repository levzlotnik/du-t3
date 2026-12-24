//! Integration tests for Tier-2 Eval B8 (`b8_multi_mod`).

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};
use du_t3_eval_b8_multi_mod::*;

type SampleSchema = TVec::lit![
    FieldTag::AsType;
    FieldTag::tag!(u8),
    FieldTag::tag!(u16),
    FieldTag::tag!(u32),
    FieldTag::tag!(flag),
];

#[test]
fn large_elim_and_packet_bytes() {
    assert_defeq::<TagSort<FieldTag::U8>, TNat::AsType>();
    assert_defeq::<TagSort<FieldTag::Flag>, TBool::AsType>();
    assert_defeq::<PacketBytes<SampleSchema>, TNat::lit!(8)>();
    assert_eq!(packet_byte_len::<SampleSchema>(), 8);
}

#[test]
fn cross_module_pi_policies() {
    type WidePred = TagPred::Lambda<IsWideTag__Lambda>;
    type WidenFn = TagTransform::Lambda<WidenTag__Lambda>;

    assert_defeq::<CountMatching<WidePred, SampleSchema>, TNat::lit!(1)>();

    type Widened = TransformSchema<WidenFn, SampleSchema>;
    type ExpectedWidened = TVec::lit![
        FieldTag::AsType;
        FieldTag::tag!(u16),
        FieldTag::tag!(u32),
        FieldTag::tag!(u32),
        FieldTag::tag!(flag),
    ];
    assert_defeq::<Widened, ExpectedWidened>();
    assert_defeq::<CountMatching<WidePred, Widened>, TNat::lit!(2)>();
    assert_defeq::<PacketBytes<Widened>, TNat::lit!(11)>();
}

#[test]
fn gat_codecs_default_align_and_wire_buf() {
    assert_eq!(alignment_of::<FieldTag::U8>(), 1);
    assert_eq!(alignment_of::<FieldTag::Flag>(), 1);
    assert_eq!(alignment_of::<FieldTag::U16>(), 2);
    assert_eq!(alignment_of::<FieldTag::U32>(), 4);

    let mut buf = WireBuf::<TNat::lit!(8)>::zeroed();
    <Eval<CodecFor<FieldTag::U8>> as FieldCodec::Value>::encode_one(&0xAB, &mut buf.as_bytes_mut()[0..1]);
    <Eval<CodecFor<FieldTag::U16>> as FieldCodec::Value>::encode_one(&0x1234, &mut buf.as_bytes_mut()[1..3]);
    <Eval<CodecFor<FieldTag::U32>> as FieldCodec::Value>::encode_one(&0xDEAD_BEEF, &mut buf.as_bytes_mut()[3..7]);
    <Eval<CodecFor<FieldTag::Flag>> as FieldCodec::Value>::encode_one(&true, &mut buf.as_bytes_mut()[7..8]);

    let verified = check_buf_for_schema::<SampleSchema, _>(&buf);
    assert_eq!(verified.len(), 8);
    assert_eq!(<Eval<CodecFor<FieldTag::U8>> as FieldCodec::Value>::decode_one(&verified[0..1]), 0xAB);
    assert_eq!(<Eval<CodecFor<FieldTag::U16>> as FieldCodec::Value>::decode_one(&verified[1..3]), 0x1234);
    assert_eq!(<Eval<CodecFor<FieldTag::U32>> as FieldCodec::Value>::decode_one(&verified[3..7]), 0xDEAD_BEEF);
    assert!(<Eval<CodecFor<FieldTag::Flag>> as FieldCodec::Value>::decode_one(&verified[7..8]));
}
