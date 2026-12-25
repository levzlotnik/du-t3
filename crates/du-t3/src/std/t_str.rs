//! `TByte` and `TStr`: compile-time UTF-8 byte strings backed by nibble pairs,
//! with `TStr::lit!("...")`, `Len`, `Concat`, `Snoc`, `Reverse`, `Eq`,
//! `StartsWith`, and zero-overhead `const` reification (`TStr::to_str`,
//! `TStr::to_bytes`).

use du_t3_core::prelude::*;

use super::t_uint::Reify;
use super::{TBool, TNat, TNibble};

du_t3_macros::program! {
    use zenum TNibble;
    use zfn TBool::And;
    use zfn TNibble::Eq as NibbleEq;

    /// An 8-bit byte stored canonically as high and low 4-bit nibbles.
    zenum TByte {
        Byte<Hi: TNibble::Value, Lo: TNibble::Value>,
    }

    impl zenum TByte {
        /// Byte equality.
        zfn Eq<Self, Other: TByte::Value>: TBool::Value {
            use TByte::intro::*;
            match Self {
                Byte<AHi: TNibble::Value, ALo: TNibble::Value> => match Other {
                    Byte<BHi: TNibble::Value, BLo: TNibble::Value> =>
                        And<NibbleEq<AHi, BHi>, NibbleEq<ALo, BLo>>,
                },
            }
        }

        /// Reify any evaluating `TByte` expression into a `const u8`.
        pub const fn to_u8<B: TByte::Expr>() -> u8
        where
            Eval<B>: Reify<u8>,
        {
            <Eval<B> as Reify<u8>>::VALUE
        }
    }

    /// A compile-time UTF-8 byte string (cons-list of [`TByte`] values).
    zenum TStr {
        Empty,
        Cons<Head: TByte::Value, Tail: TStr::Value>,
    }

    impl zenum TStr {
        /// Compile-time string literal (`TStr::lit!("hello")`). Every path is
        /// `$crate`-relative so the macro works from any crate without imports.
        pub macro_rules! lit {
            ($s:literal) => {
                $crate::builtin_str_lit!(
                    $s,
                    $crate::std::TStr::Empty,
                    $crate::std::TStr::Cons,
                    $crate::std::TByte::Byte,
                    $crate::std::TNibble::Data,
                    $crate::std::TBool::False,
                    $crate::std::TBool::True
                )
            };
        }

        /// Whether the string is empty (`Empty => True`, `Cons => False`).
        zfn IsEmpty<Self>: TBool::Value {
            use TStr::intro::*;
            match Self {
                Empty => TBool::True,
                Cons<Head: TByte::Value, Tail: TStr::Value> => TBool::False,
            }
        }

        /// Byte length of the string as a [`TNat`].
        zfn Len<Self>: TNat::Value {
            use TStr::intro::*;
            match Self {
                Empty => TNat::Zero,
                Cons<Head: TByte::Value, Tail: TStr::Value> => TNat::Succ<Len<Tail>>,
            }
        }

        /// Concatenate two strings: `Self` followed by `Other`.
        zfn Concat<Self, Other: TStr::Value>: TStr::Value {
            use TStr::intro::*;
            match Self {
                Empty => Other,
                Cons<Head: TByte::Value, Tail: TStr::Value> => Cons<Head, Concat<Tail, Other>>,
            }
        }

        /// Append a single byte `B` to the end of `Self`.
        zfn Snoc<Self, B: TByte::Value>: TStr::Value {
            use TStr::intro::*;
            match Self {
                Empty => Cons<B, Empty>,
                Cons<Head: TByte::Value, Tail: TStr::Value> => Cons<Head, Snoc<Tail, B>>,
            }
        }

        /// Reverse the bytes of `Self`.
        zfn Reverse<Self>: TStr::Value {
            use TStr::intro::*;
            match Self {
                Empty => Empty,
                Cons<Head: TByte::Value, Tail: TStr::Value> => TStr::Snoc<Reverse<Tail>, Head>,
            }
        }

        /// Byte-for-byte string equality.
        zfn Eq<Self, Other: TStr::Value>: TBool::Value {
            use TStr::intro::*;
            match Self {
                Empty => match Other {
                    Empty => TBool::True,
                    Cons<OH: TByte::Value, OT: TStr::Value> => TBool::False,
                },
                Cons<H1: TByte::Value, T1: TStr::Value> => match Other {
                    Empty => TBool::False,
                    Cons<H2: TByte::Value, T2: TStr::Value> =>
                        And<TByte::Eq<H1, H2>, Eq<T1, T2>>,
                },
            }
        }

        /// Whether `Self` starts with `Prefix`.
        zfn StartsWith<Self, Prefix: TStr::Value>: TBool::Value {
            use TStr::intro::*;
            match Prefix {
                Empty => TBool::True,
                Cons<PH: TByte::Value, PT: TStr::Value> => match Self {
                    Empty => TBool::False,
                    Cons<SH: TByte::Value, ST: TStr::Value> =>
                        And<TByte::Eq<SH, PH>, StartsWith<ST, PT>>,
                },
            }
        }

        /// Compile-time byte and UTF-8 `&'static str` reification for [`TStr`].
        pub trait ReifyStr<const MAX: usize = 256> {
            /// `(buffer, byte_len)` containing the string's raw UTF-8 bytes.
            const BYTES_BUF: ([u8; MAX], usize);

            /// Exact-length byte slice computed at compile time.
            const BYTES: &'static [u8] = Self::BYTES_BUF.0.split_at(Self::BYTES_BUF.1).0;

            /// Exact-length UTF-8 `&'static str` computed at compile time.
            const STR: &'static str = match core::str::from_utf8(Self::BYTES) {
                Ok(s) => s,
                Err(_) => panic!("TStr contains invalid UTF-8"),
            };
        }

        impl<const MAX: usize> ReifyStr<MAX> for Empty {
            const BYTES_BUF: ([u8; MAX], usize) = ([0u8; MAX], 0);
        }

        impl<const MAX: usize, Head, Tail> ReifyStr<MAX> for Cons<Head, Tail>
        where
            Head: TByte::Value + Reify<u8>,
            Tail: TStr::Value + ReifyStr<MAX>,
        {
            const BYTES_BUF: ([u8; MAX], usize) = {
                let (tail_buf, tail_len) = Tail::BYTES_BUF;
                let mut out = [0u8; MAX];
                out[0] = Head::VALUE;
                let mut i = 0;
                while i < tail_len {
                    out[i + 1] = tail_buf[i];
                    i += 1;
                }
                (out, tail_len + 1)
            };
        }

        /// Reify any evaluating `TStr` expression into a compile-time `&'static str`.
        pub const fn to_str<S: TStr::Expr>() -> &'static str
        where
            Eval<S>: ReifyStr<256>,
        {
            <Eval<S> as ReifyStr<256>>::STR
        }

        /// Reify any evaluating `TStr` expression into a compile-time `&'static [u8]`.
        pub const fn to_bytes<S: TStr::Expr>() -> &'static [u8]
        where
            Eval<S>: ReifyStr<256>,
        {
            <Eval<S> as ReifyStr<256>>::BYTES
        }
    }
}

impl<Hi: TNibble::Value + Reify<u8>, Lo: TNibble::Value + Reify<u8>> Reify<u8>
    for TByte::Byte<Hi, Lo>
{
    const VALUE: u8 = (Hi::VALUE << 4) | Lo::VALUE;
}
