//! Compile-time `du-t3` tensor layout and index algebra protecting a minimal
//! C-style raw-pointer storage (`NonNull<f32>`, pointer-sized at runtime, zero
//! stored length/strides, zero runtime bounds checks).
//!
//! # Architecture
//!
//! The module graph is acyclic and splits `safe` code from the single storage
//! module that has to dereference a raw pointer:
//!
//! * [`size`]: positive dimensions ([`Size`] `>= 1`, making zero-sized axes
//!   unrepresentable), bounded positive-size arithmetic ([`Size::Le`],
//!   [`Size::SubLe`]), and [`USize`] compile-time `usize` carriers.
//! * [`index`]: bounded axis indices ([`DimIdx`] `0 .. S`), shape-indexed
//!   multi-dimensional coordinates ([`Coord`]), the constructive
//!   `DimIdx::FromOffsetAndSlack` index builder, and the [`safe_idx!`] literal.
//! * [`layout`]: strided [`TensorLayout`] records (`Shape`, `Strides`,
//!   `Offset`), O(1) type-level transforms (`Transpose`, `BroadcastPrepend`,
//!   `SliceAxis0`), `Cosize` / `IsContiguous` / `CoordToFlat` /
//!   [`CoordToFlatIdx`] algebra, and the [`RuntimeVec`] / [`RuntimeLayout`]
//!   records with their [`SizeVecToRuntime`], [`NatVecToRuntime`], and
//!   [`LayoutToRuntime`] projections.
//! * [`span`]: the friends module. It owns the unforgeable [`SafeIndex`]
//!   capability and every span iterator ([`Span`], [`LayoutSpan`],
//!   [`DimSpan`], [`AxisSpan`]) that mints one.
//! * [`buffer`]: the **only** module allowed to use `unsafe`. It owns the
//!   object-safe [`BufferStorage`] record plus its pointer-sized owned
//!   [`Buffer`] and borrowed [`BufferRef`] witnesses, and implements
//!   `Index<SafeIndex<N>>` / `IndexMut<SafeIndex<N>>` — the one unchecked
//!   pointer addition in the crate. It knows nothing about layouts or shapes.
//! * [`tensor`]: the single pointer-sized [`Tensor`] type, generic over its
//!   storage witness, so owned and borrowed tensors share one method set.
//!   `Tensor::as_dyn` exposes the storage as
//!   `&dyn BufferStorage::AsDynTrait<BufLen>`, the object-safe view that
//!   `du_t3::program!` derives automatically, and `Tensor`'s `PartialEq`
//!   compares logical elements through the layout span rather than raw
//!   storage.
//! * [`ops`]: strided runtime kernels ([`to_contiguous`], [`add`], [`matmul`])
//!   working directly over contiguous, transposed, sliced, and broadcast
//!   tensors.
//!
//! # Safe by construction
//!
//! No code under `src/` performs a runtime bounds, length, or shape check, and
//! `unsafe` appears in exactly one module ([`buffer`]). Every safety invariant
//! is carried by a type instead:
//!
//! * `Size = One | Succ<S>` makes `BufLen >= 1` unrepresentable otherwise, so
//!   allocations never need a positivity check.
//! * `Buffer::get<I: DimIdx::AsTrait<S = N>>` needs no bounds check because a
//!   `DimIdx` is `0 .. S` by construction and `S = N` ties it to that buffer.
//! * [`CoordToFlatIdx`] turns a coordinate into a genuine `DimIdx` of bound
//!   `BufLen`, and [`SafeIndex`] can only be minted from such an index or from
//!   a span iterator, so `Tensor::get` is `&self[self.index_of::<C>()]`.
//! * `Size::Le::Call<Cosize, BufLen>: IsDefEq<TBool::True>` turns the
//!   `Cosize(L) <= BufLen` side condition of every span and kernel in [`ops`]
//!   into a `rustc`-checked obligation.
//!
//! # Quickstart
//!
//! ```
//! use core::mem::size_of;
//! use du_t3::std::TNat;
//! use du_t3_example_tensor::{
//!     add, matmul, safe_idx, BorrowedTensor, Buffer, BufferStorage, Contiguous, ContiguousTensor,
//!     Coord, DimIdx, DimSpan, Shape1, Shape2, Size, Span, TensorLayout,
//! };
//!
//! type Two = Size::lit!(2);
//! type Three = Size::lit!(3);
//! type Six = Size::lit!(6);
//!
//! let buf = Buffer::<Six, f32>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
//! assert_eq!(buf[safe_idx!(2 below 6)], 3.0);
//! assert_eq!(buf.get::<DimIdx::lit!(5 below 6)>(), &6.0);
//!
//! let tail = Span::<DimIdx::lit!(3 below 6), DimIdx::lit!(5 below 6), Six>::new();
//! assert_eq!(tail.map(|idx| buf[idx]).collect::<Vec<_>>(), vec![4.0, 5.0, 6.0]);
//! assert_eq!(DimSpan::<Two>::new().count(), 2);
//!
//! type L23 = Contiguous::Call<Shape2<Two, Three>>;
//! type L23T = TensorLayout::Transpose::Call<TNat::lit!(2), L23>;
//!
//! let a = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
//!     1.0, 2.0, 3.0,
//!     4.0, 5.0, 6.0,
//! ]).unwrap();
//! assert_eq!(
//!     size_of::<ContiguousTensor<Shape2<Two, Three>>>(),
//!     size_of::<*mut f32>(),
//! );
//! assert_eq!(*a.get::<Coord::lit![1 below 2, 2 below 3]>(), 6.0);
//! assert_eq!(a[a.index_of::<Coord::lit![0 below 2, 1 below 3]>()], 2.0);
//!
//! fn storage_at<N: Size::AsTrait>(
//!     storage: &dyn BufferStorage::AsDynTrait<N>,
//!     idx: du_t3_example_tensor::SafeIndex<N>,
//! ) -> f32 {
//!     *storage.get_idx(idx)
//! }
//! assert_eq!(storage_at(a.as_dyn(), safe_idx!(4 below 6)), 5.0);
//!
//! let tr: BorrowedTensor<'_, TNat::lit!(2), L23T, Six> = a.transpose();
//! assert_eq!(size_of_val(&tr), size_of::<*mut f32>());
//! assert!(core::ptr::eq(a.as_ptr(), tr.as_ptr()));
//! assert_eq!(*tr.get::<Coord::lit![2 below 3, 1 below 2]>(), 6.0);
//!
//! let row1 = a.slice_axis0::<DimIdx::lit!(1 below 2)>();
//! assert_eq!(*row1.get::<Coord::lit![0 below 3]>(), 4.0);
//!
//! let bias = ContiguousTensor::<Shape1<Three>>::from_slice(&[10.0, 20.0, 30.0]).unwrap();
//! let shifted = add(&a, &bias.broadcast_prepend::<Two>());
//! assert_eq!(shifted.as_slice(), &[11.0, 22.0, 33.0, 14.0, 25.0, 36.0]);
//!
//! let prod = matmul(&a, &a.transpose());
//! assert_eq!(prod.as_slice(), &[14.0, 32.0, 32.0, 77.0]);
//! ```

#[doc(hidden)]
pub use du_t3 as __du_t3;

pub mod buffer;
#[forbid(unsafe_code)]
pub mod index;
#[forbid(unsafe_code)]
pub mod layout;
#[forbid(unsafe_code)]
pub mod ops;
#[forbid(unsafe_code)]
pub mod size;
#[forbid(unsafe_code)]
pub mod span;
#[forbid(unsafe_code)]
pub mod tensor;

use du_t3::std::TVec;

pub use crate::buffer::{Buffer, BufferRef, BufferStorage};
pub use crate::index::{Coord, DimIdx, idx_of};
pub use crate::layout::{
    ColExtent, Contiguous, CoordToFlat, CoordToFlatIdx, DotCoord, LayoutToRuntime, MaxSpan, NatHead,
    NatVecEq, NatVecToRuntime, RowExtent, RowMajorStrides, RuntimeLayout, RuntimeVec, ShapeNumel,
    SizeHead, SizeVecToRuntime, SliceAxis0, TensorLayout,
};
pub use crate::ops::{add, matmul, to_contiguous};
pub use crate::size::{NatSuccToSize, NatToUSize, Size, USize, len_of};
pub use crate::span::{AxisSpan, DimSpan, LayoutSpan, SafeAxisIdx, SafeIndex, Span, safe_idx};
pub use crate::tensor::{BorrowedTensor, ContiguousTensor, Tensor};

/// Compile-time shape of a rank-1 tensor with extent `D0`.
pub type Shape1<D0> = TVec::lit![Size::AsType; D0];

/// Compile-time shape of a rank-2 tensor with `R` rows and `C` columns.
pub type Shape2<R, C> = TVec::lit![Size::AsType; R, C];

/// Compile-time shape of a rank-3 tensor with extents `D0`, `D1`, and `D2`.
pub type Shape3<D0, D1, D2> = TVec::lit![Size::AsType; D0, D1, D2];
