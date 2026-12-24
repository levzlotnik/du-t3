//! Integration tests for zero-copy frames.

du_t3::setup!();
use du_t3::std::{TNat, TList};
use du_t3_ds_u1_zero_copy_frame::*;

type Layout = TList::lit![Field::AsType; Field::U8, Field::U16];
type Schema4 = Eval<MakeSchema<TNat::lit!(4), Layout>>;
type Fields4 = Schema::Fields<Schema4>;

#[test]
fn layout_offsets_and_widths() {
    assert_defeq::<TotalWidth<Layout>, TNat::lit!(3)>();
    assert_defeq::<FieldOffset<Fields4, TNat::lit!(0)>, TNat::lit!(0)>();
    assert_defeq::<FieldOffset<Fields4, TNat::lit!(1)>, TNat::lit!(1)>();
    assert_defeq::<FieldWidthAt<Fields4, TNat::lit!(0)>, TNat::lit!(1)>();
    assert_defeq::<FieldWidthAt<Fields4, TNat::lit!(1)>, TNat::lit!(2)>();
}

#[test]
fn zero_copy_read_write_roundtrip() {
    let mut bytes = [0u8; 4];
    let mut frame = FrameViewMut::<Schema4>::new(&mut bytes);
    frame.write_u8::<TNat::lit!(0)>(0xAB);
    frame.write_u16::<TNat::lit!(1)>(0x1234);
    let view = frame.as_view();
    assert_eq!(view.read_u8::<TNat::lit!(0)>(), 0xAB);
    assert_eq!(view.read_u16::<TNat::lit!(1)>(), 0x1234);
    assert_eq!(view.as_bytes(), &[0xAB, 0x34, 0x12, 0]);
}

#[test]
fn checksum_and_framing() {
    assert_eq!(checksum(&[1, 2, 3, 250]), 0u8);
    assert_eq!(FrameKind::from_tag(FrameKind::Data.tag()), Some(FrameKind::Data));
    assert_eq!(FrameKind::from_tag(FrameKind::Ack.tag()), Some(FrameKind::Ack));
    assert_eq!(FrameKind::from_tag(FrameKind::Control.tag()), Some(FrameKind::Control));
    assert_eq!(FrameKind::from_tag(99), None);

    let bytes = [1u8, 2, 3, 4];
    let frame = FrameView::<Schema4>::new(&bytes);
    assert_eq!(frame_checksum(&frame), 10);
}