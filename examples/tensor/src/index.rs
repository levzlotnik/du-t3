//! Statically bounded dimension indices ([`DimIdx`]) and multi-dimensional
//! coordinates ([`Coord`]) proven in-bounds for a tensor's compile-time shape.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

use crate::size::{NatSuccToSize, NatToUSize, Size, USize};

du_t3::program! {
    /// A 0-based index strictly below a positive dimension `S: Size` (`0 .. S`).
    zenum DimIdx: <S: Size::AsTrait> -> Type {
        /// Index `0` below any positive dimension `S`.
        IZero<S: Size::AsTrait> => DimIdx::AsTrait<S = S>,
        /// Index `I + 1` below `Succ<K>`, given `I` below `K`.
        ISucc<K: Size::AsTrait, I: DimIdx::AsTrait<S = K>>
            => DimIdx::AsTrait<S = Size::Succ<K>>,
    }

    impl DimIdx {
        /// Bounded dimension-index literal `DimIdx::lit!(i below s)`.
        ///
        /// Supports `0 <= i < s <= 24` and rejects `s == 0` or `i >= s` at
        /// compile time. Every expanded path is `$crate`-relative.
        pub macro_rules! lit {
            ($i:tt below 0) => {
                compile_error!("DimIdx bound must be >= 1")
            };
            (0 below $s:tt) => {
                $crate::index::DimIdx::IZero<$crate::size::Size::lit!($s)>
            };
            ($i:tt below 1) => {
                compile_error!("DimIdx index out of bounds (must satisfy i < s)")
            };
            ($i:tt below $s:tt) => {
                $crate::index::DimIdx::lit!(@dec_i $i, $s)
            };
            (@dec_i 1, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 0, $s) };
            (@dec_i 2, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 1, $s) };
            (@dec_i 3, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 2, $s) };
            (@dec_i 4, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 3, $s) };
            (@dec_i 5, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 4, $s) };
            (@dec_i 6, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 5, $s) };
            (@dec_i 7, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 6, $s) };
            (@dec_i 8, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 7, $s) };
            (@dec_i 9, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 8, $s) };
            (@dec_i 10, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 9, $s) };
            (@dec_i 11, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 10, $s) };
            (@dec_i 12, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 11, $s) };
            (@dec_i 13, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 12, $s) };
            (@dec_i 14, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 13, $s) };
            (@dec_i 15, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 14, $s) };
            (@dec_i 16, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 15, $s) };
            (@dec_i 17, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 16, $s) };
            (@dec_i 18, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 17, $s) };
            (@dec_i 19, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 18, $s) };
            (@dec_i 20, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 19, $s) };
            (@dec_i 21, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 20, $s) };
            (@dec_i 22, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 21, $s) };
            (@dec_i 23, $s:tt) => { $crate::index::DimIdx::lit!(@dec_s 22, $s) };
            (@dec_i $other:tt, $s:tt) => {
                compile_error!("DimIdx::lit! index out of bounds or exceeds supported range 0..24")
            };
            (@dec_s $ip:tt, 2) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(1), $crate::index::DimIdx::lit!($ip below 1)>
            };
            (@dec_s $ip:tt, 3) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(2), $crate::index::DimIdx::lit!($ip below 2)>
            };
            (@dec_s $ip:tt, 4) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(3), $crate::index::DimIdx::lit!($ip below 3)>
            };
            (@dec_s $ip:tt, 5) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(4), $crate::index::DimIdx::lit!($ip below 4)>
            };
            (@dec_s $ip:tt, 6) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(5), $crate::index::DimIdx::lit!($ip below 5)>
            };
            (@dec_s $ip:tt, 7) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(6), $crate::index::DimIdx::lit!($ip below 6)>
            };
            (@dec_s $ip:tt, 8) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(7), $crate::index::DimIdx::lit!($ip below 7)>
            };
            (@dec_s $ip:tt, 9) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(8), $crate::index::DimIdx::lit!($ip below 8)>
            };
            (@dec_s $ip:tt, 10) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(9), $crate::index::DimIdx::lit!($ip below 9)>
            };
            (@dec_s $ip:tt, 11) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(10), $crate::index::DimIdx::lit!($ip below 10)>
            };
            (@dec_s $ip:tt, 12) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(11), $crate::index::DimIdx::lit!($ip below 11)>
            };
            (@dec_s $ip:tt, 13) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(12), $crate::index::DimIdx::lit!($ip below 12)>
            };
            (@dec_s $ip:tt, 14) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(13), $crate::index::DimIdx::lit!($ip below 13)>
            };
            (@dec_s $ip:tt, 15) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(14), $crate::index::DimIdx::lit!($ip below 14)>
            };
            (@dec_s $ip:tt, 16) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(15), $crate::index::DimIdx::lit!($ip below 15)>
            };
            (@dec_s $ip:tt, 17) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(16), $crate::index::DimIdx::lit!($ip below 16)>
            };
            (@dec_s $ip:tt, 18) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(17), $crate::index::DimIdx::lit!($ip below 17)>
            };
            (@dec_s $ip:tt, 19) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(18), $crate::index::DimIdx::lit!($ip below 18)>
            };
            (@dec_s $ip:tt, 20) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(19), $crate::index::DimIdx::lit!($ip below 19)>
            };
            (@dec_s $ip:tt, 21) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(20), $crate::index::DimIdx::lit!($ip below 20)>
            };
            (@dec_s $ip:tt, 22) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(21), $crate::index::DimIdx::lit!($ip below 21)>
            };
            (@dec_s $ip:tt, 23) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(22), $crate::index::DimIdx::lit!($ip below 22)>
            };
            (@dec_s $ip:tt, 24) => {
                $crate::index::DimIdx::ISucc<$crate::size::Size::lit!(23), $crate::index::DimIdx::lit!($ip below 23)>
            };
            (@dec_s $ip:tt, $other:tt) => {
                compile_error!("DimIdx::lit! supports bounds in 1..=24")
            };
        }

        /// Builds a [`crate::span::SafeIndex`] from a compile-time literal
        /// index: `safe_idx!(2 below 6)` is a storage offset proven to lie
        /// below the positive dimension `Size::lit!(6)`.
        ///
        /// The macro lives on the `DimIdx` domain because `du_t3::program!`
        /// only emits `macro_rules!` items attached to a domain; it is
        /// re-exported at the crate root as `safe_idx!`. Both the bound and the
        /// index are bound to local type aliases first, so no `lit!` invocation
        /// ever sits immediately before the closing `>` of a generic argument
        /// list.
        pub macro_rules! safe_idx {
            ($i:tt below $s:tt $(,)?) => {{
                type Bound = $crate::size::Size::lit!($s);
                type Idx = $crate::index::DimIdx::lit!($i below $s);
                $crate::span::SafeIndex::<Bound>::from_dim_idx::<Idx>()
            }};
        }

        /// Converts a bounded index `0 .. S` into its Peano natural value.
        zfn ToNat<Self>: TNat::AsTrait {
            use DimIdx::intro::*;
            match Self as DimIdx::AsTrait<S: Size::AsTrait = Self::S> {
                IZero<S: Size::AsTrait> => TNat::Zero,
                ISucc<K: Size::AsTrait, I: DimIdx::AsTrait<S = K>> =>
                    TNat::Succ<ToNat::Call<I>>,
            }
        }

        /// Converts a bounded index `0 .. S` into a [`USize`] carrier.
        zfn ToUSize<Self>: USize::AsTrait {
            NatToUSize::Call<DimIdx::ToNat::Call<Self>>
        }

        /// Ordering proof: index `Start` lies at or before index `End`, both
        /// bounded by the same positive dimension `B`.
        ///
        /// Collapsing the two `DimIdx::ToNat` projections into one named
        /// judgement lets [`crate::span::Span`] state its
        /// `Start <= End` side condition without mentioning a nested `Call`
        /// projection in its own `where` clause.
        zfn InOrder<
            Start: DimIdx::AsTrait<S = B>,
            End: DimIdx::AsTrait<S = B>,
            B: Size::AsTrait,
        >: TBool::AsTrait {
            TNat::Le::Call<DimIdx::ToNat::Call<Start>, DimIdx::ToNat::Call<End>>
        }

        /// Builds the unique bounded index with value `Off` and bound
        /// `NatSuccToSize<Off + Slack>`.
        ///
        /// This is the constructive heart of check-free tensor indexing. It
        /// recurses strictly on `Off`, so Size-Change Termination is immediate,
        /// and every result it produces *is* a `DimIdx` — the bound is a
        /// by-product of the value rather than a separately checked constraint.
        ///
        /// Feeding it `Off = CoordToFlat<..>` and
        /// `Slack = Size::SubLe<BufLen, Off + 1>` yields an index whose bound
        /// normalizes to `BufLen` exactly when `Off < BufLen`, and saturates
        /// into a *larger* bound (rejected by [`crate::buffer::Buffer::get`])
        /// otherwise.
        zfn FromOffsetAndSlack<Off: TNat::AsTrait, Slack: TNat::AsTrait>:
            DimIdx::AsTrait<S = NatSuccToSize::Call<TNat::Add::Call<Off, Slack>>>
        {
            use TNat::intro::*;
            match Off {
                Zero => DimIdx::IZero<NatSuccToSize::Call<Slack>>,
                Succ<K: TNat::AsTrait> => DimIdx::ISucc<
                    NatSuccToSize::Call<TNat::Add::Call<K, Slack>>,
                    FromOffsetAndSlack::Call<K, Slack>,
                >,
            }
        }
    }

    /// A multi-dimensional coordinate statically proven to lie in-bounds for
    /// `Shape` of rank `N`.
    zenum Coord: <N: TNat::AsTrait, Shape: TVec::AsTrait<Size::AsType>> -> Type {
        /// The unique coordinate of a 0-dimensional (scalar) tensor.
        CNil => Coord::AsTrait<N = TNat::Zero, Shape = TVec::VNil<Size::AsType>>,
        /// Prepends a bounded axis index `Idx` (below `D`) onto a coordinate
        /// for the remaining axes `Rest`.
        CCons<
            K: TNat::AsTrait,
            D: Size::AsTrait,
            Rest: TVec::AsTrait<Size::AsType, N = K>,
            Idx: DimIdx::AsTrait<S = D>,
            Tail: Coord::AsTrait<N = K, Shape = Rest>,
        > => Coord::AsTrait<
            N = TNat::Succ<K>,
            Shape = TVec::VCons<Size::AsType, D, Rest>,
        >,
    }

    impl Coord {
        /// Multi-dimensional coordinate literal:
        /// `Coord::lit![]` builds `CNil`, and
        /// `Coord::lit![0 below 2, 1 below 3]` builds nested `CCons` terms
        /// with inferred rank and tail shape. Every path is `$crate`-relative.
        pub macro_rules! lit {
            () => {
                $crate::index::Coord::CNil
            };
            ($i:tt below $s:tt $(,)?) => {
                $crate::index::Coord::CCons<
                    $crate::__du_t3::std::TNat::Zero,
                    $crate::size::Size::lit!($s),
                    $crate::__du_t3::std::TVec::VNil<$crate::size::Size::AsType>,
                    $crate::index::DimIdx::lit!($i below $s),
                    $crate::index::Coord::CNil,
                >
            };
            ($i:tt below $s:tt, $($ri:tt below $rs:tt),+ $(,)?) => {
                $crate::index::Coord::CCons<
                    $crate::index::Coord::lit!(@count $($rs),+),
                    $crate::size::Size::lit!($s),
                    $crate::__du_t3::std::TVec::lit![
                        $crate::size::Size::AsType;
                        $($crate::size::Size::lit!($rs)),+
                    ],
                    $crate::index::DimIdx::lit!($i below $s),
                    $crate::index::Coord::lit![$($ri below $rs),+],
                >
            };
            (@count $x:tt) => {
                $crate::__du_t3::std::TNat::Succ<$crate::__du_t3::std::TNat::Zero>
            };
            (@count $x:tt, $($rest:tt),+) => {
                $crate::__du_t3::std::TNat::Succ<$crate::index::Coord::lit!(@count $($rest),+)>
            };
        }
    }
}

/// Runtime `usize` value of the bounded index `I`.
///
/// The value is projected through [`DimIdx::ToUSize`], so every caller needs
/// exactly one proof obligation (`(): DimIdx::ToUSize::CanCall<I>`, discharged
/// by the solver for any `I: DimIdx::AsTrait`) and no hand-written reification
/// trait.
#[inline]
pub fn idx_of<I>() -> usize
where
    I: DimIdx::AsTrait,
    (): DimIdx::ToUSize::CanCall<I>,
{
    <DimIdx::ToUSize::Call<I> as USize::AsTrait>::SIZE
}
