//! Zero-copy binary protocol frames with compile-time field bounds.
//!
//! A [`Schema`] pairs a byte capacity with a vector of [`Field`] descriptors.
//! [`FrameView`] and [`FrameViewMut`] borrow caller-owned buffers and only
//! permit reads/writes whose `Offset + Width` fits the schema capacity.

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::{TBool, TNat, TList};

du_t3::program! {
    use zfn TNat::Add as _;
    use zfn Field::Width as _;

    /// Fixed-width binary field descriptors.
    zenum Field {
        U8,
        U16,
        U32,
    }

    impl zenum Field {
        /// Byte width of the field.
        zfn Width<Self>: TNat::Value {
            use Field::intro::*;
            match Self {
                U8 => TNat::lit!(1),
                U16 => TNat::lit!(2),
                U32 => TNat::lit!(4),
            }
        }
    }

    /// A frame schema: capacity plus the field layout.
    zstruct Schema {
        type Cap: TNat::Value;
        type Fields: TList::Value<Field::AsType>;
    }

    /// Total byte width of a field vector.
    zfn TotalWidth<Fields: TList::Value<Field::AsType>>: TNat::Value {
        use TList::intro::*;
        match Fields {
            Nil<Field::AsType> => TNat::Zero,
            Cons<Field::AsType, Head: Field::Value, Tail: TList::Value<Field::AsType>> =>
                TNat::Add<Field::Width<Head>, TotalWidth<Tail>>,
        }
    }

    /// Byte offset of the `I`-th field in a field vector.
    zfn FieldOffset<
        Fields: TList::Value<Field::AsType>,
        I: TNat::Value,
    >: TNat::Value {
        use TList::intro::*;
        match I {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => match Fields {
                Nil<Field::AsType> => TNat::Zero,
                Cons<Field::AsType, Head: Field::Value, Tail: TList::Value<Field::AsType>> =>
                    TNat::Add<Field::Width<Head>, FieldOffset<Tail, K>>,
            },
        }
    }

    /// Byte width of the `I`-th field in a field vector.
    zfn FieldWidthAt<
        Fields: TList::Value<Field::AsType>,
        I: TNat::Value,
    >: TNat::Value {
        use TList::intro::*;
        match I {
            TNat::Zero => match Fields {
                Nil<Field::AsType> => TNat::Zero,
                Cons<Field::AsType, Head: Field::Value, Tail: TList::Value<Field::AsType>> =>
                    Field::Width<Head>,
            },
            TNat::Succ<K: TNat::Value> => match Fields {
                Nil<Field::AsType> => TNat::Zero,
                Cons<Field::AsType, Head: Field::Value, Tail: TList::Value<Field::AsType>> =>
                    FieldWidthAt<Tail, K>,
            },
        }
    }

    /// `A <= B` on natural numbers.
    zfn LeNat<A: TNat::Value, B: TNat::Value>: TBool::Value {
        match A {
            TNat::Zero => TBool::True,
            TNat::Succ<K: TNat::Value> => match B {
                TNat::Zero => TBool::False,
                TNat::Succ<J: TNat::Value> => LeNat<K, J>,
            },
        }
    }

    /// Build a schema whose fields fit within `Cap`.
    zfn MakeSchema<
        Cap: TNat::Value,
        Fields: TList::Value<Field::AsType>,
    >: Schema::Value
    where
        LeNat<TotalWidth<Fields>, Cap> := TBool::True,
    {
        Schema::Value {
            type Cap = Cap;
            type Fields = Fields;
        }
    }

    impl<'a, S: Schema::Value> FrameView<'a, S> {
        /// Borrow an immutable frame, checking the runtime capacity.
        pub fn new(bytes: &'a [u8]) -> Self
        where
            Eval<Schema::Cap<S>>: TNat::Reify,
        {
            assert!(bytes.len() >= TNat::to_usize::<Schema::Cap<S>>());
            Self {
                bytes,
                _marker: PhantomData,
            }
        }

        /// Read a `u8` at compile-time-checked offset `Off`.
        ///
        /// Reading past the schema capacity fails to compile:
        /// ```compile_fail
        /// use du_t3::std::{TNat, TList};
        /// use du_t3_ds_u1_zero_copy_frame::{Field, FrameView, MakeSchema};
        /// type S = Eval<MakeSchema<
        ///     TNat::lit!(2),
        ///     TList::lit![Field::AsType; Field::U8, Field::U8],
        /// >>;
        /// let bytes = [0u8; 2];
        /// let frame = FrameView::<S>::new(&bytes);
        /// let _ = frame.read_u8::<TNat::lit!(2)>();
        /// ```
        pub fn read_u8<Off: TNat::Value>(&self) -> u8
        where
            TNat::Add<Off, TNat::lit!(1)>: TNat::Value,
            LeNat<TNat::Add<Off, TNat::lit!(1)>, Schema::Cap<S>> := TBool::True,
            Eval<Off>: TNat::Reify,
        {
            self.bytes[TNat::to_usize::<Off>()]
        }

        /// Read a little-endian `u16` at compile-time-checked offset `Off`.
        ///
        /// A two-byte read at offset 1 in a two-byte frame fails to compile:
        /// ```compile_fail
        /// use du_t3::std::{TNat, TList};
        /// use du_t3_ds_u1_zero_copy_frame::{Field, FrameView, MakeSchema};
        /// type S = Eval<MakeSchema<
        ///     TNat::lit!(2),
        ///     TList::lit![Field::AsType; Field::U8, Field::U8],
        /// >>;
        /// let bytes = [0u8; 2];
        /// let frame = FrameView::<S>::new(&bytes);
        /// let _ = frame.read_u16::<TNat::lit!(1)>();
        /// ```
        pub fn read_u16<Off: TNat::Value>(&self) -> u16
        where
            TNat::Add<Off, TNat::lit!(2)>: TNat::Value,
            LeNat<TNat::Add<Off, TNat::lit!(2)>, Schema::Cap<S>> := TBool::True,
            Eval<Off>: TNat::Reify,
        {
            let at = TNat::to_usize::<Off>();
            u16::from_le_bytes([self.bytes[at], self.bytes[at + 1]])
        }

        /// Borrow the underlying bytes.
        pub fn as_bytes(&self) -> &'a [u8] {
            self.bytes
        }
    }

    impl<'a, S: Schema::Value> FrameViewMut<'a, S> {
        /// Borrow a mutable frame, checking the runtime capacity.
        pub fn new(bytes: &'a mut [u8]) -> Self
        where
            Eval<Schema::Cap<S>>: TNat::Reify,
        {
            assert!(bytes.len() >= TNat::to_usize::<Schema::Cap<S>>());
            Self {
                bytes,
                _marker: PhantomData,
            }
        }

        /// Write a `u8` at compile-time-checked offset `Off`.
        pub fn write_u8<Off: TNat::Value>(&mut self, value: u8)
        where
            TNat::Add<Off, TNat::lit!(1)>: TNat::Value,
            LeNat<TNat::Add<Off, TNat::lit!(1)>, Schema::Cap<S>> := TBool::True,
            Eval<Off>: TNat::Reify,
        {
            let at = TNat::to_usize::<Off>();
            self.bytes[at] = value;
        }

        /// Write a little-endian `u16` at compile-time-checked offset `Off`.
        pub fn write_u16<Off: TNat::Value>(&mut self, value: u16)
        where
            TNat::Add<Off, TNat::lit!(2)>: TNat::Value,
            LeNat<TNat::Add<Off, TNat::lit!(2)>, Schema::Cap<S>> := TBool::True,
            Eval<Off>: TNat::Reify,
        {
            let at = TNat::to_usize::<Off>();
            let bytes = value.to_le_bytes();
            self.bytes[at] = bytes[0];
            self.bytes[at + 1] = bytes[1];
        }

        /// Reborrow the mutable frame as an immutable view.
        pub fn as_view(&self) -> FrameView<'_, S> {
            FrameView {
                bytes: self.bytes,
                _marker: PhantomData,
            }
        }
    }
}

/// Immutable zero-copy frame view.
pub struct FrameView<'a, S: Schema::Value> {
    bytes: &'a [u8],
    _marker: PhantomData<fn() -> S>,
}

/// Mutable zero-copy frame view.
pub struct FrameViewMut<'a, S: Schema::Value> {
    bytes: &'a mut [u8],
    _marker: PhantomData<fn() -> S>,
}

/// Protocol framing kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// Data payload.
    Data,
    /// Acknowledgement.
    Ack,
    /// Control message.
    Control,
}

impl FrameKind {
    /// Wire tag for this framing kind.
    pub fn tag(self) -> u8 {
        match self {
            FrameKind::Data => 1,
            FrameKind::Ack => 2,
            FrameKind::Control => 3,
        }
    }

    /// Parse a wire tag.
    pub fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(FrameKind::Data),
            2 => Some(FrameKind::Ack),
            3 => Some(FrameKind::Control),
            _ => None,
        }
    }
}

/// Additive checksum helper.
pub fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &byte| acc.wrapping_add(byte))
}

/// Checksum of a frame's bytes.
pub fn frame_checksum<S: Schema::Value>(frame: &FrameView<'_, S>) -> u8 {
    checksum(frame.as_bytes())
}