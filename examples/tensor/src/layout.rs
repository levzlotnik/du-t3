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
use crate::size::{NatSuccToSize, NatToUSize, Size, USize};

du_t3::program! {
    /// A compile-time strided layout for a rank-`NDims` tensor:
    /// `flat_offset(c) = Offset + Σ c_i * Strides_i`.
    zstruct TensorLayout<NDims: TNat::AsTrait> {
        /// Positive dimension extents along each axis.
        type Shape: TVec::AsTrait<Size::AsType, N = NDims>;
        /// Non-negative strides (in elements) along each axis; stride `0`
        /// encodes broadcasting.
        type Strides: TVec::AsTrait<TNat::AsType, N = NDims>;
        /// Base offset (in elements) into the underlying flat buffer.
        type Offset: TNat::AsTrait;
    }

    /// Extracts the leading [`Size`] from a non-empty shape vector as a full
    /// `Size::AsTrait` term (stronger than polymorphic `TVec::Head`'s
    /// `TypeCheck<Size::AsType>`).
    zfn SizeHead<
        K: TNat::AsTrait,
        V: TVec::AsTrait<Size::AsType, N = TNat::Succ<K>>,
    >: Size::AsTrait {
        use TVec::intro::*;
        match V as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<Size::AsType> => !,
            VCons<Size::AsType, Head: Size::AsTrait, Tail: TVec::AsTrait<Size::AsType>> => Head,
        }
    }

    /// Extracts the leading [`TNat`] from a non-empty stride vector as a full
    /// `TNat::AsTrait` term.
    zfn NatHead<
        K: TNat::AsTrait,
        V: TVec::AsTrait<TNat::AsType, N = TNat::Succ<K>>,
    >: TNat::AsTrait {
        use TVec::intro::*;
        match V as TVec::AsTrait<TNat::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<TNat::AsType> => !,
            VCons<TNat::AsType, Head: TNat::AsTrait, Tail: TVec::AsTrait<TNat::AsType>> => Head,
        }
    }

    /// Total number of logical elements in shape `S` (product of extents).
    zfn ShapeNumel<S: TVec::AsTrait<Size::AsType>>: Size::AsTrait {
        use TVec::intro::*;
        match S as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = S::N> {
            VNil<Size::AsType> => Size::One,
            VCons<Size::AsType, Head: Size::AsTrait, Tail: TVec::AsTrait<Size::AsType>> =>
                Size::Mul::Call<Head, ShapeNumel::Call<Tail>>,
        }
    }

    /// Standard C-order (row-major) strides for shape `S`
    /// (for example `[2, 3, 4] -> [12, 4, 1]`).
    zfn RowMajorStrides<S: TVec::AsTrait<Size::AsType>>:
        TVec::AsTrait<TNat::AsType, N = S::N>
    {
        use TVec::intro::*;
        match S as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = S::N> {
            VNil<Size::AsType> => VNil<TNat::AsType>,
            VCons<Size::AsType, Head: Size::AsTrait, Tail: TVec::AsTrait<Size::AsType>> =>
                VCons<
                    TNat::AsType,
                    Size::ToNat::Call<ShapeNumel::Call<Tail>>,
                    RowMajorStrides::Call<Tail>,
                >,
        }
    }

    /// Constructs the canonical zero-offset row-major contiguous layout for
    /// shape `S`.
    zfn Contiguous<S: TVec::AsTrait<Size::AsType>>: TensorLayout::AsTrait<S::N> {
        TensorLayout::AsTrait<S::N> {
            type Shape = S;
            type Strides = RowMajorStrides::Call<S>;
            type Offset = TNat::Zero;
        }
    }

    /// Maximum relative element offset reachable by any in-bounds coordinate:
    /// `Σ (shape_i - 1) * stride_i`.
    zfn MaxSpan<
        Shape: TVec::AsTrait<Size::AsType>,
        Strides: TVec::AsTrait<TNat::AsType, N = Shape::N>,
    >: TNat::AsTrait {
        use TVec::intro::*;
        match Shape as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = Shape::N> {
            VNil<Size::AsType> => TNat::Zero,
            VCons<Size::AsType, D: Size::AsTrait, Rest: TVec::AsTrait<Size::AsType>> =>
                TNat::Add::Call<
                    TNat::Mul::Call<
                        Size::Pred::Call<D>,
                        NatHead::Call<Rest::N, Strides>,
                    >,
                    MaxSpan::Call<
                        Rest,
                        TVec::Tail::Call<TNat::AsType, Rest::N, Strides>,
                    >,
                >,
        }
    }

    /// Structural helper for [`DotCoord`], binding `Strides` directly to
    /// `C`'s rank index so matching on `C` refines `Strides`'s length in the
    /// `CCons` arm.
    zfn DotCoordByCoord<
        C: Coord::AsTrait,
        Strides: TVec::AsTrait<TNat::AsType, N = <C as Coord::HasElim>::N>,
    >: TNat::AsTrait {
        use Coord::intro::*;
        match C as Coord::AsTrait<
            N: TNat::AsTrait = C::N,
            Shape: TVec::AsTrait<Size::AsType> = C::Shape,
        > {
            CNil => TNat::Zero,
            CCons<
                K: TNat::AsTrait,
                D: Size::AsTrait,
                Rest: TVec::AsTrait<Size::AsType, N = K>,
                Idx: DimIdx::AsTrait<S = D>,
                Tail: Coord::AsTrait<N = K, Shape = Rest>,
            > => TNat::Add::Call<
                TNat::Mul::Call<
                    DimIdx::ToNat::Call<Idx>,
                    NatHead::Call<K, Strides>,
                >,
                DotCoordByCoord::Call<
                    Tail,
                    TVec::Tail::Call<TNat::AsType, K, Strides>,
                >,
            >,
        }
    }

    /// Inner product of a statically bounded coordinate `C` with `Strides`.
    zfn DotCoord<
        N: TNat::AsTrait,
        Shape: TVec::AsTrait<Size::AsType, N = N>,
        Strides: TVec::AsTrait<TNat::AsType, N = N>,
        C: Coord::AsTrait<N = N, Shape = Shape>,
    >: TNat::AsTrait {
        DotCoordByCoord::Call<C, Strides>
    }

    /// Elementwise equality of two equal-length `TNat` vectors.
    zfn NatVecEq<
        A: TVec::AsTrait<TNat::AsType>,
        B: TVec::AsTrait<TNat::AsType, N = A::N>,
    >: TBool::AsTrait {
        use TVec::intro::*;
        match A as TVec::AsTrait<TNat::AsType, N: TNat::AsTrait = A::N> {
            VNil<TNat::AsType> => TBool::True,
            VCons<TNat::AsType, H1: TNat::AsTrait, T1: TVec::AsTrait<TNat::AsType>> =>
                TBool::And::Call<
                    TNat::EqNat::Call<H1, NatHead::Call<T1::N, B>>,
                    NatVecEq::Call<T1, TVec::Tail::Call<TNat::AsType, T1::N, B>>,
                >,
        }
    }

    impl<NDims: TNat::AsTrait> TensorLayout<NDims> {
        /// Number of logical elements described by this layout.
        zfn Numel<Self>: Size::AsTrait {
            ShapeNumel::Call<TensorLayout::Shape<NDims, Self>>
        }

        /// Minimum flat buffer length needed to safely address every in-bounds
        /// coordinate: `1 + Offset + MaxSpan<Shape, Strides>`.
        zfn Cosize<Self>: Size::AsTrait {
            NatSuccToSize::Call<
                TNat::Add::Call<
                    TensorLayout::Offset<NDims, Self>,
                    MaxSpan::Call<
                        TensorLayout::Shape<NDims, Self>,
                        TensorLayout::Strides<NDims, Self>,
                    >,
                >,
            >
        }

        /// Whether the layout is zero-offset and matches row-major strides.
        zfn IsContiguous<Self>: TBool::AsTrait {
            TBool::And::Call<
                TNat::EqNat::Call<TensorLayout::Offset<NDims, Self>, TNat::Zero>,
                NatVecEq::Call<
                    TensorLayout::Strides<NDims, Self>,
                    RowMajorStrides::Call<TensorLayout::Shape<NDims, Self>>,
                >,
            >
        }

        /// Reverses the axes and strides while preserving `Offset` (zero-copy).
        zfn Transpose<Self>: TensorLayout::AsTrait<NDims> {
            TensorLayout::AsTrait<NDims> {
                type Shape = TVec::Reverse::Call<Size::AsType, TensorLayout::Shape<NDims, Self>>;
                type Strides = TVec::Reverse::Call<TNat::AsType, TensorLayout::Strides<NDims, Self>>;
                type Offset = TensorLayout::Offset<NDims, Self>;
            }
        }

        /// Prepends a new leading broadcast axis of extent `D` and stride `0`.
        zfn BroadcastPrepend<Self, D: Size::AsTrait>: TensorLayout::AsTrait<TNat::Succ<NDims>> {
            TensorLayout::AsTrait<TNat::Succ<NDims>> {
                type Shape = TVec::VCons<Size::AsType, D, TensorLayout::Shape<NDims, Self>>;
                type Strides = TVec::VCons<TNat::AsType, TNat::Zero, TensorLayout::Strides<NDims, Self>>;
                type Offset = TensorLayout::Offset<NDims, Self>;
            }
        }
    }

    /// Internal builder for [`SliceAxis0`], keeping the inline struct literal
    /// free of the outer `SizeHead::CanCall` bound on `Idx`.
    zfn SliceAxis0Raw<
        K: TNat::AsTrait,
        L: TensorLayout::AsTrait<TNat::Succ<K>>,
        IdxNat: TNat::AsTrait,
    >: TensorLayout::AsTrait<K> {
        TensorLayout::AsTrait<K> {
            type Shape = TVec::Tail::Call<Size::AsType, K, TensorLayout::Shape<TNat::Succ<K>, L>>;
            type Strides = TVec::Tail::Call<TNat::AsType, K, TensorLayout::Strides<TNat::Succ<K>, L>>;
            type Offset = TNat::Add::Call<
                TensorLayout::Offset<TNat::Succ<K>, L>,
                TNat::Mul::Call<
                    IdxNat,
                    NatHead::Call<K, TensorLayout::Strides<TNat::Succ<K>, L>>,
                >,
            >;
        }
    }

    /// Drops axis `0` and advances `Offset` by `DimIdx::ToNat<Idx> * stride_0`.
    zfn SliceAxis0<
        K: TNat::AsTrait,
        L: TensorLayout::AsTrait<TNat::Succ<K>>,
        Idx: DimIdx::AsTrait<
            S = SizeHead::Call<K, TensorLayout::Shape<TNat::Succ<K>, L>>,
        >,
    >: TensorLayout::AsTrait<K>
    where
        (): SizeHead::CanCall<K, TensorLayout::Shape<TNat::Succ<K>, L>>,
    {
        SliceAxis0Raw::Call<K, L, DimIdx::ToNat::Call<Idx>>
    }

    /// Evaluates the flat buffer index for coordinate `C` under layout `L`:
    /// `Offset + DotCoord<Shape, Strides, C>`.
    zfn CoordToFlat<
        NDims: TNat::AsTrait,
        L: TensorLayout::AsTrait<NDims>,
        C: Coord::AsTrait<N = NDims, Shape = TensorLayout::Shape<NDims, L>>,
    >: TNat::AsTrait {
        TNat::Add::Call<
            TensorLayout::Offset<NDims, L>,
            DotCoord::Call<
                NDims,
                TensorLayout::Shape<NDims, L>,
                TensorLayout::Strides<NDims, L>,
                C,
            >,
        >
    }

    /// Constructive bounded flat-storage index for coordinate `C` under layout
    /// `L`.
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
    ///
    /// Because the slack absorbs any difference between the layout's reachable
    /// span and the storage length, transposed, broadcast, and sliced layouts
    /// (`Cosize < BufLen`) all reduce `S` to `BufLen` with no special cases.
    zfn CoordToFlatIdx<
        NDims: TNat::AsTrait,
        L: TensorLayout::AsTrait<NDims>,
        BufLen: Size::AsTrait,
        C: Coord::AsTrait<N = NDims, Shape = TensorLayout::Shape<NDims, L>>,
    >: DimIdx::AsTrait {
        DimIdx::FromOffsetAndSlack::Call<
            CoordToFlat::Call<NDims, L, C>,
            Size::SubLe::Call<
                BufLen,
                NatSuccToSize::Call<CoordToFlat::Call<NDims, L, C>>,
            >,
        >
    }

    /// Leading extent of a rank-2 layout (its number of rows).
    zfn RowExtent<L: TensorLayout::AsTrait<TNat::lit!(2)>>: Size::AsTrait {
        SizeHead::Call<TNat::lit!(1), TensorLayout::Shape<TNat::lit!(2), L>>
    }

    /// Trailing extent of a rank-2 layout (its number of columns).
    zfn ColExtent<L: TensorLayout::AsTrait<TNat::lit!(2)>>: Size::AsTrait {
        SizeHead::Call<
            TNat::Zero,
            TVec::Tail::Call<
                Size::AsType,
                TNat::lit!(1),
                TensorLayout::Shape<TNat::lit!(2), L>,
            >,
        >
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

    /// Pointwise conversion of a positive-size shape into a `TNat` vector of
    /// the same length, preserving every extent's value.
    zfn SizeVecToNatVec<S: TVec::AsTrait<Size::AsType>>:
        TVec::AsTrait<TNat::AsType, N = S::N>
    {
        use TVec::intro::*;
        match S as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = S::N> {
            VNil<Size::AsType> => VNil<TNat::AsType>,
            VCons<Size::AsType, Head: Size::AsTrait, Tail: TVec::AsTrait<Size::AsType>> =>
                VCons<
                    TNat::AsType,
                    Size::ToNat::Call<Head>,
                    SizeVecToNatVec::Call<Tail>,
                >,
        }
    }

    /// Runtime `usize` extents of a compile-time `TVec<Size>` shape.
    zfn SizeVecToRuntime<S: TVec::AsTrait<Size::AsType>>: RuntimeVec::AsTrait {
        NatVecToRuntime::Call<SizeVecToNatVec::Call<S>>
    }

    /// Runtime `usize` strides of a compile-time `TVec<TNat>` stride vector.
    zfn NatVecToRuntime<S: TVec::AsTrait<TNat::AsType>>: RuntimeVec::AsTrait {
        use TVec::intro::*;
        match S as TVec::AsTrait<TNat::AsType, N: TNat::AsTrait = S::N> {
            VNil<TNat::AsType> => RuntimeVec::AsTrait {
                fn push_into(out: &mut Vec<usize>) {
                    let _ = out;
                }
            },
            VCons<TNat::AsType, Head: TNat::AsTrait, Tail: TVec::AsTrait<TNat::AsType>> =>
                RuntimeVec::AsTrait {
                    fn push_into(out: &mut Vec<usize>) {
                        let head: usize =
                            <NatToUSize::Call<Head> as USize::AsTrait>::SIZE;
                        out.push(head);
                        <NatVecToRuntime::Call<Tail> as RuntimeVec::AsTrait>::push_into(out);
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
        NDims: TNat::AsTrait,
        L: TensorLayout::AsTrait<NDims>,
    >: RuntimeLayout::AsTrait {
        RuntimeLayout::AsTrait {
            fn shape() -> Vec<usize> {
                <SizeVecToRuntime::Call<TensorLayout::Shape<NDims, L>> as RuntimeVec::AsTrait>::to_vec()
            }

            fn strides() -> Vec<usize> {
                <NatVecToRuntime::Call<TensorLayout::Strides<NDims, L>> as RuntimeVec::AsTrait>::to_vec()
            }

            fn offset() -> usize {
                <NatToUSize::Call<TensorLayout::Offset<NDims, L>> as USize::AsTrait>::SIZE
            }
        }
    }
}


