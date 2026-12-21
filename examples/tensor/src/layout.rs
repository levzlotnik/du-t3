//! Compile-time strided tensor layouts ([`TensorLayout`]), layout transforms
//! (`Transpose`, `BroadcastPrepend`, `SliceAxis0`), coordinate-to-flat offset
//! algebra, constructive bounded-index construction, and the `du-t3` records
//! that project a layout into runtime extents and strides ([`RuntimeVec`],
//! [`SizeVecToRuntime`], [`NatVecToRuntime`], [`RuntimeLayout`],
//! [`LayoutToRuntime`]).
//!
//! Every runtime projection is a `zstruct` record plus a `zfn`: there is no
//! hand-written `trait` in this module, so the runtime `Vec<usize>` view of a
//! compile-time vector is derived by the same dependent-type machinery as the
//! rest of the layout algebra.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

use crate::index::{Coord, DimIdx};
use crate::size::{Size, USize};

du_t3::program! {
    use zfn TNat::{Add as _, Mul as _, EqNat as _};
    use zfn TBool::And as _;
    use zfn TVec::{Tail as _, Reverse as _};
    use zfn Size::{Pred as _, Mul as _, ToNat as _, ToUSize as _, SubLe as _};
    use zfn DimIdx::ToNat as _;
    use zfn crate::size::{NatSuccToSize, NatToUSize};

    /// A compile-time strided layout for a rank-`NDims` tensor:
    /// `flat_offset(c) = Offset + Σ c_i * Strides_i`.
    zstruct TensorLayout<NDims: TNat::Value> {
        /// Positive dimension extents along each axis.
        type Shape: TVec::Value<Size::AsType, N = NDims>;
        /// Non-negative strides (in elements) along each axis; stride `0`
        /// encodes broadcasting.
        type Strides: TVec::Value<TNat::AsType, N = NDims>;
        /// Base offset (in elements) into the underlying flat buffer.
        type Offset: TNat::Value;
    }

    /// Monomorphic list of positive [`Size`] extents used internally for
    /// pairwise layout reductions.
    zenum SizeList {
        /// Empty extent list.
        SNil,
        /// Head extent followed by the remaining extents.
        SCons<Head: Size::Value, Tail: SizeList::Value>,
    }

    /// Monomorphic list of [`TNat`] values used internally for pairwise stride
    /// and coordinate reductions.
    zenum NatList {
        /// Empty natural list.
        NNil,
        /// Head natural followed by the remaining naturals.
        NCons<Head: TNat::Value, Tail: NatList::Value>,
    }

    /// Converts a shape vector into a monomorphic [`SizeList`].
    zfn ShapeToList<S: TVec::Value<Size::AsType>>: SizeList::Value {
        use TVec::intro::*;
        match S as TVec::Value<Size::AsType, N: TNat::Value = S::N> {
            VNil<Size::AsType> => SizeList::SNil,
            VCons<Size::AsType, Head: Size::Value, Tail: TVec::Value<Size::AsType>> =>
                SizeList::SCons<Head, ShapeToList<Tail>>,
        }
    }

    /// Converts a `TNat` vector into a monomorphic [`NatList`].
    zfn NatVecToList<S: TVec::Value<TNat::AsType>>: NatList::Value {
        use TVec::intro::*;
        match S as TVec::Value<TNat::AsType, N: TNat::Value = S::N> {
            VNil<TNat::AsType> => NatList::NNil,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> =>
                NatList::NCons<Head, NatVecToList<Tail>>,
        }
    }

    /// Converts a bounded multi-dimensional coordinate into a [`NatList`] of
    /// its axis offsets.
    zfn CoordToList<C: Coord::Value>: NatList::Value {
        use Coord::intro::*;
        match C as Coord::Value<
            N: TNat::Value = C::N,
            Shape: TVec::Value<Size::AsType> = C::Shape,
        > {
            CNil => NatList::NNil,
            CCons<
                K: TNat::Value,
                D: Size::Value,
                Rest: TVec::Value<Size::AsType, N = K>,
                Idx: DimIdx::Value<S = D>,
                Tail: Coord::Value<N = K, Shape = Rest>,
            > => NatList::NCons<DimIdx::ToNat<Idx>, CoordToList<Tail>>,
        }
    }

    /// Extracts the leading [`Size`] from a non-empty shape vector as a full
    /// `Size::Value` term (stronger than polymorphic `TVec::Head`'s
    /// `OfType<Size::AsType>`).
    zfn SizeHead<
        K: TNat::Value,
        V: TVec::Value<Size::AsType, N = TNat::Succ<K>>,
    >: Size::Value {
        use TVec::intro::*;
        match V as TVec::Value<Size::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<Size::AsType> => !,
            VCons<Size::AsType, Head: Size::Value, Tail: TVec::Value<Size::AsType>> => Head,
        }
    }

    /// Extracts the leading [`TNat`] from a non-empty stride vector as a full
    /// `TNat::Value` term.
    zfn NatHead<
        K: TNat::Value,
        V: TVec::Value<TNat::AsType, N = TNat::Succ<K>>,
    >: TNat::Value {
        use TVec::intro::*;
        match V as TVec::Value<TNat::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<TNat::AsType> => !,
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> => Head,
        }
    }

    /// Total number of logical elements in shape `S` (product of extents).
    zfn ShapeNumel<S: TVec::Value<Size::AsType>>: Size::Value {
        use TVec::intro::*;
        match S as TVec::Value<Size::AsType, N: TNat::Value = S::N> {
            VNil<Size::AsType> => Size::One,
            VCons<Size::AsType, Head: Size::Value, Tail: TVec::Value<Size::AsType>> => {
                let RestNumel: Size::Value = ShapeNumel<Tail>;
                Size::Mul<Head, RestNumel>
            },
        }
    }

    /// Standard C-order (row-major) strides for shape `S`
    /// (for example `[2, 3, 4] -> [12, 4, 1]`).
    zfn RowMajorStrides<S: TVec::Value<Size::AsType>>:
        TVec::Value<TNat::AsType, N = S::N>
    {
        use TVec::intro::*;
        match S as TVec::Value<Size::AsType, N: TNat::Value = S::N> {
            VNil<Size::AsType> => VNil<TNat::AsType>,
            VCons<Size::AsType, Head: Size::Value, Tail: TVec::Value<Size::AsType>> => {
                let TailNumel: Size::Value = ShapeNumel<Tail>;
                let HeadStride: TNat::Value = Size::ToNat<TailNumel>;
                let TailStrides: TVec::Value<TNat::AsType, N = Tail::N> = RowMajorStrides<Tail>;
                VCons<TNat::AsType, HeadStride, TailStrides>
            },
        }
    }

    /// Pairwise helper for [`MaxSpan`] over monomorphic lists.
    zfn MaxSpanList<S: SizeList::Value, St: NatList::Value>: TNat::Value {
        use SizeList::intro::*;
        match S {
            SNil => TNat::Zero,
            SCons<D: Size::Value, Rest: SizeList::Value> => match St {
                NatList::NNil => TNat::Zero,
                NatList::NCons<Stride: TNat::Value, RestSt: NatList::Value> => {
                    let MaxCoord: TNat::Value = Size::Pred<D>;
                    let AxisSpan: TNat::Value = TNat::Mul<MaxCoord, Stride>;
                    let RestSpan: TNat::Value = MaxSpanList<Rest, RestSt>;
                    TNat::Add<AxisSpan, RestSpan>
                },
            },
        }
    }

    /// Maximum relative element offset reachable by any in-bounds coordinate:
    /// `Σ (shape_i - 1) * stride_i`.
    zfn MaxSpan<
        Shape: TVec::Value<Size::AsType>,
        Strides: TVec::Value<TNat::AsType>,
    >: TNat::Value {
        let SL: SizeList::Value = ShapeToList<Shape>;
        let StL: NatList::Value = NatVecToList<Strides>;
        MaxSpanList<SL, StL>
    }

    /// Pairwise inner product of two monomorphic [`NatList`]s.
    zfn DotNatList<A: NatList::Value, B: NatList::Value>: TNat::Value {
        use NatList::intro::*;
        match A {
            NNil => TNat::Zero,
            NCons<H1: TNat::Value, T1: NatList::Value> => match B {
                NNil => TNat::Zero,
                NCons<H2: TNat::Value, T2: NatList::Value> => {
                    let Prod: TNat::Value = TNat::Mul<H1, H2>;
                    let Rest: TNat::Value = DotNatList<T1, T2>;
                    TNat::Add<Prod, Rest>
                },
            },
        }
    }

    /// Inner product of a statically bounded coordinate `C` with `Strides`.
    zfn DotCoord<
        Len: TNat::Value,
        Shape: TVec::Value<Size::AsType>,
        Strides: TVec::Value<TNat::AsType>,
        C: Coord::Value,
    >: TNat::Value {
        let CL: NatList::Value = CoordToList<C>;
        let StL: NatList::Value = NatVecToList<Strides>;
        DotNatList<CL, StL>
    }

    /// Elementwise equality of two monomorphic [`NatList`]s.
    zfn NatListEq<A: NatList::Value, B: NatList::Value>: TBool::Value {
        use NatList::intro::*;
        match A {
            NNil => match B {
                NNil => TBool::True,
                NCons<H2: TNat::Value, T2: NatList::Value> => TBool::False,
            },
            NCons<H1: TNat::Value, T1: NatList::Value> => match B {
                NNil => TBool::False,
                NCons<H2: TNat::Value, T2: NatList::Value> => {
                    let HeadEq: TBool::Value = TNat::EqNat<H1, H2>;
                    let TailEq: TBool::Value = NatListEq<T1, T2>;
                    TBool::And<HeadEq, TailEq>
                },
            },
        }
    }

    /// Elementwise equality of two equal-length `TNat` vectors.
    zfn NatVecEq<
        A: TVec::Value<TNat::AsType>,
        B: TVec::Value<TNat::AsType>,
    >: TBool::Value {
        let AL: NatList::Value = NatVecToList<A>;
        let BL: NatList::Value = NatVecToList<B>;
        NatListEq<AL, BL>
    }

    impl<NDims: TNat::Canonical> TensorLayout<NDims> {
        /// Number of logical elements described by this layout.
        zfn Numel<Self>: Size::Value {
            let Sh: TVec::Value<Size::AsType, N = NDims> = TensorLayout::Shape<NDims, Self>;
            ShapeNumel<Sh>
        }

        /// Minimum flat buffer length needed to safely address every in-bounds
        /// coordinate: `1 + Offset + MaxSpan<Shape, Strides>`.
        zfn Cosize<Self>: Size::Value {
            let SL: SizeList::Value = ShapeToList<TensorLayout::Shape<NDims, Self>>;
            let StL: NatList::Value = NatVecToList<TensorLayout::Strides<NDims, Self>>;
            let Span: TNat::Value = MaxSpanList<SL, StL>;
            let MaxOff: TNat::Value = TNat::Add<TensorLayout::Offset<NDims, Self>, Span>;
            NatSuccToSize<MaxOff>
        }

        /// Whether the layout is zero-offset and matches row-major strides.
        zfn IsContiguous<Self>: TBool::Value {
            match TensorLayout::Offset<NDims, Self> as TNat::Value {
                TNat::Zero => {
                    let ExpectedStrides: TVec::Value<TNat::AsType, N = NDims> =
                        RowMajorStrides<TensorLayout::Shape<NDims, Self>>;
                    let ActualL: NatList::Value = NatVecToList<TensorLayout::Strides<NDims, Self>>;
                    let ExpectedL: NatList::Value = NatVecToList<ExpectedStrides>;
                    NatListEq<ActualL, ExpectedL>
                },
                TNat::Succ<K: TNat::Value> => TBool::False,
            }
        }

        /// Reverses the axes and strides while preserving `Offset` (zero-copy).
        zfn Transpose<Self>: TensorLayout::Value<NDims> {
            let RevShape: TVec::Value<Size::AsType, N = NDims> =
                TVec::Reverse<Size::AsType, TensorLayout::Shape<NDims, Self>>;
            let RevStrides: TVec::Value<TNat::AsType, N = NDims> =
                TVec::Reverse<TNat::AsType, TensorLayout::Strides<NDims, Self>>;
            TensorLayout::Value<NDims> {
                type Shape = RevShape;
                type Strides = RevStrides;
                type Offset = TensorLayout::Offset<NDims, Self>;
            }
        }

        /// Prepends a new leading broadcast axis of extent `D` and stride `0`.
        zfn BroadcastPrepend<Self, D: Size::Value>: TensorLayout::Value<TNat::Succ<NDims>> {
            TensorLayout::Value<TNat::Succ<NDims>> {
                type Shape = TVec::VCons<Size::AsType, D, TensorLayout::Shape<NDims, Self>>;
                type Strides = TVec::VCons<TNat::AsType, TNat::Zero, TensorLayout::Strides<NDims, Self>>;
                type Offset = TensorLayout::Offset<NDims, Self>;
            }
        }
    }

    /// Internal builder for [`SliceAxis0`], keeping the inline struct literal
    /// free of any `DimIdx` bound on `Idx`.
    zfn SliceAxis0Raw<
        K: TNat::Canonical,
        L: TensorLayout::Value<TNat::Succ<K>>,
        IdxNat: TNat::Value,
    >: TensorLayout::Value<K> {
        let Stride0: TNat::Value = NatHead<K, TensorLayout::Strides<TNat::Succ<K>, L>>;
        let Delta: TNat::Value = TNat::Mul<IdxNat, Stride0>;
        let NewOffset: TNat::Value = TNat::Add<TensorLayout::Offset<TNat::Succ<K>, L>, Delta>;
        let NewShape: TVec::Value<Size::AsType, N = K> =
            TVec::Tail<Size::AsType, K, TensorLayout::Shape<TNat::Succ<K>, L>>;
        let NewStrides: TVec::Value<TNat::AsType, N = K> =
            TVec::Tail<TNat::AsType, K, TensorLayout::Strides<TNat::Succ<K>, L>>;
        TensorLayout::Value<K> {
            type Shape = NewShape;
            type Strides = NewStrides;
            type Offset = NewOffset;
        }
    }

    /// Drops axis `0` and advances `Offset` by `DimIdx::ToNat<Idx> * stride_0`.
    zfn SliceAxis0<
        K: TNat::Canonical,
        L: TensorLayout::Value<TNat::Succ<K>>,
        Idx: DimIdx::Value,
    >: TensorLayout::Value<K> {
        let IdxNat: TNat::Value = DimIdx::ToNat<Idx>;
        SliceAxis0Raw<K, L, IdxNat>
    }

    /// Evaluates the flat buffer index for coordinate `C` under layout `L`:
    /// `Offset + DotCoord<Shape, Strides, C>`.
    zfn CoordToFlat<
        NDims: TNat::Canonical,
        L: TensorLayout::Value<NDims>,
        C: Coord::Value<N = NDims>,
    >: TNat::Value {
        let CL: NatList::Value = CoordToList<C>;
        let StL: NatList::Value = NatVecToList<TensorLayout::Strides<NDims, L>>;
        let Dot: TNat::Value = DotNatList<CL, StL>;
        TNat::Add<TensorLayout::Offset<NDims, L>, Dot>
    }

    /// Leading extent of a rank-2 layout (its number of rows).
    zfn RowExtent<L: TensorLayout::Value<TNat::lit!(2)>>: Size::Value {
        let Sh: TVec::Value<Size::AsType, N = TNat::lit!(2)> =
            TensorLayout::Shape<TNat::lit!(2), L>;
        SizeHead<TNat::lit!(1), Sh>
    }

    /// Trailing extent of a rank-2 layout (its number of columns).
    zfn ColExtent<L: TensorLayout::Value<TNat::lit!(2)>>: Size::Value {
        let TailShape: TVec::Value<Size::AsType, N = TNat::lit!(1)> = TVec::Tail<
            Size::AsType,
            TNat::lit!(1),
            TensorLayout::Shape<TNat::lit!(2), L>,
        >;
        SizeHead<TNat::Zero, TailShape>
    }

    /// Runtime projection of a compile-time `TVec<usize>`-shaped value into
    /// slab `Vec` storage.
    ///
    /// Extents and strides are the only parts of a layout that must exist at
    /// runtime (they drive strided iteration); keeping them behind a record
    /// with an associated `push_into` lets every consumer stay generic over the
    /// type-level vector while still materializing one plain `Vec<usize>`.
    zstruct RuntimeVec {
        /// Appends each element from outermost to innermost.
        fn push_into(out: &mut Vec<usize>);

        /// Materializes the vector as a plain `Vec<usize>`.
        fn to_vec() -> Vec<usize> {
            let mut out = Vec::new();
            Self::push_into(&mut out);
            out
        }
    }

    /// Runtime `usize` extents of a compile-time `TVec<Size>` shape.
    zfn SizeVecToRuntime<S: TVec::Value<Size::AsType>>: RuntimeVec::Value {
        use TVec::intro::*;
        match S as TVec::Value<Size::AsType, N: TNat::Value = S::N> {
            VNil<Size::AsType> => RuntimeVec::Value {
                fn push_into(out: &mut Vec<usize>) {
                    let _ = out;
                }
            },
            VCons<Size::AsType, Head: Size::Value, Tail: TVec::Value<Size::AsType>> => {
                let HeadSize: USize::Value = Size::ToUSize<Head>;
                let TailVec: RuntimeVec::Value = SizeVecToRuntime<Tail>;
                RuntimeVec::Value {
                    fn push_into(out: &mut Vec<usize>) {
                        out.push(<HeadSize as USize::Value>::SIZE);
                        <TailVec as RuntimeVec::Value>::push_into(out);
                    }
                }
            },
        }
    }

    /// Runtime `usize` strides of a compile-time `TVec<TNat>` stride vector.
    zfn NatVecToRuntime<S: TVec::Value<TNat::AsType>>: RuntimeVec::Value {
        use TVec::intro::*;
        match S as TVec::Value<TNat::AsType, N: TNat::Value = S::N> {
            VNil<TNat::AsType> => RuntimeVec::Value {
                fn push_into(out: &mut Vec<usize>) {
                    let _ = out;
                }
            },
            VCons<TNat::AsType, Head: TNat::Value, Tail: TVec::Value<TNat::AsType>> => {
                let HeadSize: USize::Value = NatToUSize<Head>;
                let TailVec: RuntimeVec::Value = NatVecToRuntime<Tail>;
                RuntimeVec::Value {
                    fn push_into(out: &mut Vec<usize>) {
                        out.push(<HeadSize as USize::Value>::SIZE);
                        <TailVec as RuntimeVec::Value>::push_into(out);
                    }
                }
            },
        }
    }

    /// Runtime shape, strides, and base offset of a compile-time layout.
    ///
    /// This is the single runtime window into [`TensorLayout`]: strided
    /// iteration reads it instead of recomputing pointer arithmetic from
    /// unchecked offsets.
    zstruct RuntimeLayout {
        /// Axis extents from outermost to innermost.
        fn shape() -> Vec<usize>;

        /// Axis strides (in elements) from outermost to innermost.
        fn strides() -> Vec<usize>;

        /// Base element offset into the backing storage.
        fn offset() -> usize;
    }

    /// Projects a compile-time layout `L` of rank `NDims` into its runtime
    /// shape, strides, and offset.
    zfn LayoutToRuntime<
        NDims: TNat::Canonical,
        L: TensorLayout::Value<NDims>,
    >: RuntimeLayout::Value {
        let ShapeVec: RuntimeVec::Value = SizeVecToRuntime<TensorLayout::Shape<NDims, L>>;
        let StridesVec: RuntimeVec::Value = NatVecToRuntime<TensorLayout::Strides<NDims, L>>;
        let OffSize: USize::Value = NatToUSize<TensorLayout::Offset<NDims, L>>;
        RuntimeLayout::Value {
            fn shape() -> Vec<usize> {
                <ShapeVec as RuntimeVec::Value>::to_vec()
            }

            fn strides() -> Vec<usize> {
                <StridesVec as RuntimeVec::Value>::to_vec()
            }

            fn offset() -> usize {
                <OffSize as USize::Value>::SIZE
            }
        }
    }
}

/// Witness carrier for [`Contiguous`] implementing `TensorLayout::Interface<N>`
/// for any `N` definitionally equal to `S`'s length.
pub struct ContiguousCarrier<S, Strides>(core::marker::PhantomData<fn() -> (S, Strides)>);

impl<N, S, Strides> TensorLayout::Interface<N> for ContiguousCarrier<S, Strides>
where
    N: TNat::Value,
    S: TVec::Term<Size::AsType, N: IsDefEq<N>>,
    Strides: TVec::Term<TNat::AsType, N: IsDefEq<N>>,
{
    type Shape = S;
    type Strides = Strides;
    type Offset = TNat::Zero;
}

/// Constructs the canonical zero-offset row-major contiguous layout for
/// shape `S`.
pub type Contiguous<S> = TensorLayout::Data<
    <S as TVec::Intro<Size::AsType>>::N,
    ContiguousCarrier<S, RowMajorStrides<S>>,
>;

/// Constructive bounded flat-storage index for coordinate `C` under layout `L`.
///
/// The result is a genuine [`DimIdx`] whose bound normalizes to `BufLen`
/// exactly for coordinates that address a reachable element, which is what
/// lets [`crate::buffer::Buffer`] dereference its raw pointer with no bounds
/// check and no runtime comparison:
///
/// * [`CoordToFlat`] is the non-negative offset `Off`;
/// * `Size::SubLe<BufLen, Off + 1>` is the slack left above `Off`, and it
///   saturates to `0` as soon as `Off + 1` exceeds `BufLen`;
/// * `DimIdx::FromOffsetAndSlack` rebuilds an index of bound
///   `NatSuccToSize<Off + Slack>`, which is `BufLen` by arithmetic — and
///   strictly larger than `BufLen` in the saturated case, so an
///   out-of-bounds coordinate is a type error instead of a panic.
pub type CoordToFlatIdx<NDims, L, BufLen, C> = DimIdx::FromOffsetAndSlack<
    CoordToFlat<NDims, L, C>,
    Size::SubLe<BufLen, crate::size::NatSuccToSize<CoordToFlat<NDims, L, C>>>,
>;
