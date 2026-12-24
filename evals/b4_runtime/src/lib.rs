//! Tier-1 runtime-interop DX benchmark: stateful `zenum` constructors with
//! named runtime fields, `zstruct` records with lifetimes `'a`, `const`, `fn`,
//! and `AsDynTrait` dynamic dispatch, domain-attached `macro_rules!`, and
//! typestate compile-fail guards.
//!
//! # Sending on an unauthenticated frame is a compile error
//!
//! ```compile_fail
//! use du_t3_dx_bench_runtime::{ConnState, Frame, send_frame};
//!
//! let f = Frame::OpenFrame::new(7);
//! let _ = send_frame::<ConnState::Open, _>(&f);
//! ```

#![no_std]

du_t3::setup!();

use du_t3::std::{TBool, TList, TNat};

du_t3::program! {
    use zenum TBool;
    use zenum TNat;
    use zenum TList;
    use zfn TNat::Add;

    /// Connection typestate.
    zenum ConnState {
        Closed,
        Open,
        Authed,
    }

    /// Stateful frame indexed by its connection state `S: ConnState::Value`.
    zenum Frame: <S: ConnState::Value> -> Type {
        ClosedFrame => Frame::Value<S = ConnState::Closed>,
        OpenFrame {
            id: u32,
        } => Frame::Value<S = ConnState::Open>,
        AuthedFrame {
            id: u32,
            token: u64,
        } => Frame::Value<S = ConnState::Authed>,
    }

    /// Scalar column field kind.
    zenum FieldKind {
        U32,
        Flag,
        Str,
    }

    /// Dependent field codec carrying a lifetime `'a`, an unbounded runtime
    /// `Val` type, a `const TAG`, and a runtime formatting `fn`.
    zstruct FieldCodec<'a> {
        type Kind: FieldKind::Value;
        type Val;
        const TAG: &'static str;
        const IS_FIXED: bool;
        fn label(value: &Self::Val) -> &'a str;
    }

    /// Object-safe dynamic summary record (`FieldSummary::AsDynTrait<'a>`).
    zstruct FieldSummary<'a> {
        const TAG: &'static str;
        fn tag(&self) -> &'a str;
        fn byte_width(&self) -> usize;
    }

    impl zenum ConnState {
        /// Domain-attached literal helper (`ConnState::lit!(authed)`).
        pub macro_rules! lit {
            (closed) => { $crate::ConnState::Closed };
            (open) => { $crate::ConnState::Open };
            (authed) => { $crate::ConnState::Authed };
        }

        /// Whether frames in state `Self` may be transmitted (`Authed => True`, else `False`).
        zfn CanSend<Self>: TBool::Value {
            ?can_send
        }

        /// Next state after authentication (`Open => Authed`, `Authed => Authed`, `Closed => Closed`).
        zfn NextOnAuth<Self>: ConnState::Value {
            ?next_on_auth
        }

        /// Whether `Self` is the terminal `Closed` state.
        zfn IsTerminal<Self>: TBool::Value {
            ?is_terminal
        }
    }

    impl zenum FieldKind {
        /// Fixed byte width of `Self` (`U32 => 4`, `Flag => 1`, `Str => 0`).
        zfn ByteWidth<Self>: TNat::Value {
            ?field_width
        }

        /// Whether `Self` has fixed byte width (`U32 | Flag => True`, `Str => False`).
        zfn IsFixed<Self>: TBool::Value {
            ?field_is_fixed
        }
    }

    /// Build a [`FieldCodec`] record for field kind `K`:
    /// - `U32`: `Val = u32`, `TAG = "u32"`, `IS_FIXED = true`, `label = |_| "u32"`
    /// - `Flag`: `Val = bool`, `TAG = "bool"`, `IS_FIXED = true`, `label = |b| if *b { "true" } else { "false" }`
    /// - `Str`: `Val = &'a str`, `TAG = "str"`, `IS_FIXED = false`, `label = |s| *s`
    zfn MakeFieldCodec<'a, K: FieldKind::Value>: FieldCodec::Value<'a> {
        ?make_codec
    }

    /// Sum the fixed byte widths of every [`FieldKind`] in schema list `S`.
    zfn SchemaBytes<S: TList::Value<FieldKind::AsType>>: TNat::Value {
        ?schema_bytes
    }

    /// Build an object-safe [`FieldSummary`] record for kind `K`
    /// (`U32 => ("u32", 4)`, `Flag => ("bool", 1)`, `Str => ("str", 0)`).
    zfn WrapSummary<'a, K: FieldKind::Value>: FieldSummary::Value<'a> {
        ?wrap_summary
    }
}

/// Runtime wrapper carrying borrowed metadata and implementing
/// `FieldSummary::Interface<'a>` for heterogeneous `&dyn FieldSummary::AsDynTrait<'a>` dispatch.
pub struct SummaryView<'a> {
    /// Borrowed field tag.
    pub label: &'a str,
    /// Fixed byte width (`0` for variable-width fields).
    pub width: usize,
}

impl<'a> FieldSummary::Interface<'a> for SummaryView<'a> {
    const TAG: &'static str = "dynamic";
    fn tag(&self) -> &'a str {
        self.label
    }
    fn byte_width(&self) -> usize {
        self.width
    }
}

/// Runtime guard: only frames whose state `S` satisfies `ConnState::CanSend<S> == True`
/// may be sent.
pub fn send_frame<S, F>(frame: &F) -> bool
where
    S: ConnState::Value,
    ConnState::CanSend<S>: IsDefEq<TBool::True>,
    F: Frame::Value<S = S>,
{
    let _ = frame;
    true
}
