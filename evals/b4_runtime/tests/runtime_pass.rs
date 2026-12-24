//! Runtime and compile-time verification tests for `du-t3-dx-bench-runtime`.

use du_t3::{Eval, IsDefEq, OfType, Type};
use du_t3::std::{TBool, TList, TNat};

use du_t3_dx_bench_runtime::{
    ConnState, FieldCodec, FieldKind, FieldSummary, Frame, MakeFieldCodec, SchemaBytes,
    SummaryView, WrapSummary, send_frame,
};

fn assert_defeq<T: Type, L: OfType<T> + IsDefEq<R>, R: OfType<T>>() {}

#[test]
fn typestate_and_stateful_frames() {
    assert_defeq::<TBool::AsType, ConnState::CanSend<ConnState::lit!(closed)>, TBool::False>();
    assert_defeq::<TBool::AsType, ConnState::CanSend<ConnState::lit!(open)>, TBool::False>();
    assert_defeq::<TBool::AsType, ConnState::CanSend<ConnState::lit!(authed)>, TBool::True>();

    assert_defeq::<ConnState::AsType, ConnState::NextOnAuth<ConnState::Closed>, ConnState::Closed>();
    assert_defeq::<ConnState::AsType, ConnState::NextOnAuth<ConnState::Open>, ConnState::Authed>();
    assert_defeq::<ConnState::AsType, ConnState::NextOnAuth<ConnState::Authed>, ConnState::Authed>();

    assert_defeq::<TBool::AsType, ConnState::IsTerminal<ConnState::Closed>, TBool::True>();
    assert_defeq::<TBool::AsType, ConnState::IsTerminal<ConnState::Authed>, TBool::False>();

    let authed = Frame::AuthedFrame::new(42, 0xCAFE);
    assert_eq!(authed.id, 42);
    assert_eq!(authed.token, 0xCAFE);
    assert!(send_frame::<ConnState::Authed, _>(&authed));
}

#[test]
fn zstruct_codecs_schema_and_dyn_dispatch() {
    type U32Codec<'a> = Eval<MakeFieldCodec<'a, FieldKind::U32>>;
    type FlagCodec<'a> = Eval<MakeFieldCodec<'a, FieldKind::Flag>>;
    type StrCodec<'a> = Eval<MakeFieldCodec<'a, FieldKind::Str>>;

    assert_eq!(<U32Codec<'_> as FieldCodec::Value<'_>>::TAG, "u32");
    assert!(<U32Codec<'_> as FieldCodec::Value<'_>>::IS_FIXED);
    assert_eq!(<U32Codec<'_> as FieldCodec::Value<'_>>::label(&99), "u32");

    assert_eq!(<FlagCodec<'_> as FieldCodec::Value<'_>>::label(&true), "true");
    assert_eq!(<FlagCodec<'_> as FieldCodec::Value<'_>>::label(&false), "false");

    let sample = "hello";
    assert_eq!(<StrCodec<'_> as FieldCodec::Value<'_>>::label(&sample), "hello");
    assert!(!<StrCodec<'_> as FieldCodec::Value<'_>>::IS_FIXED);

    type Schema = TList::lit![FieldKind::AsType; FieldKind::U32, FieldKind::Flag, FieldKind::Str, FieldKind::U32];
    assert_eq!(TNat::to_usize::<SchemaBytes<Schema>>(), 9);

    type S0<'a> = Eval<WrapSummary<'a, FieldKind::U32>>;
    type S1<'a> = Eval<WrapSummary<'a, FieldKind::Flag>>;
    type S2<'a> = Eval<WrapSummary<'a, FieldKind::Str>>;

    assert_eq!(<S0<'_> as FieldSummary::Value<'_>>::TAG, "u32");
    assert_eq!(<S1<'_> as FieldSummary::Value<'_>>::TAG, "bool");
    assert_eq!(<S2<'_> as FieldSummary::Value<'_>>::TAG, "str");

    let d0 = FieldSummary::Data::new(SummaryView { label: "u32", width: 4 });
    let d1 = FieldSummary::Data::new(SummaryView { label: "bool", width: 1 });
    let d2 = FieldSummary::Data::new(SummaryView { label: "str", width: 0 });
    let views: [&dyn FieldSummary::AsDynTrait<'_>; 3] = [&d0, &d1, &d2];
    assert_eq!(views[0].tag(), "u32");
    assert_eq!(views[0].byte_width(), 4);
    assert_eq!(views[1].tag(), "bool");
    assert_eq!(views[1].byte_width(), 1);
    assert_eq!(views[2].tag(), "str");
    assert_eq!(views[2].byte_width(), 0);
}
