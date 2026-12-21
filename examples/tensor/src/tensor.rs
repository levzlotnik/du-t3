//! The one pointer-sized [`Tensor`] type: a compile-time [`TensorLayout`]
//! protecting a `BufferStorage` witness, with zero stored dimensions, zero
//! stored strides, and zero runtime bounds checks.
//!
//! Ownership is a type parameter. `Tensor<NDims, L, BufLen>` owns a
//! [`Buffer`]; `Tensor<NDims, L, BufLen, BufferRef<'a, BufLen, f32>>` borrows
//! one. Both are `size_of::<*mut f32>()` bytes, and every read/view method is
//! defined exactly once on the unified type.
//!
//! Coherent addressing goes through [`crate::span::SafeIndex`]: `Tensor::get`
//! is literally `&self[self.index_of::<C>()]`, and the span helpers
//! ([`Tensor::layout_span`], [`Tensor::row_span`], [`Tensor::col_span`]) hand
//! safe offsets to the runtime kernels.

du_t3::setup!();
use core::fmt;
use core::marker::PhantomData;
use core::ops::{Index, IndexMut};

use du_t3::std::{TBool, TNat, TVec};

use crate::buffer::BufferStorage::Canonical as _;
use crate::buffer::{Buffer, BufferRef, BufferStorage};
use crate::index::{Coord, DimIdx};
use crate::layout::{
    ColExtent, Contiguous, CoordToFlatIdx, LayoutToRuntime, RowExtent, RowMajorStrides,
    RuntimeLayout, ShapeNumel, SizeHead, SliceAxis0, TensorLayout,
};
use crate::size::{Size, USize};
use crate::span::{AxisSpan, LayoutSpan, SafeAxisIdx, SafeIndex};

/// An owned or borrowed, pointer-sized tensor.
///
/// The rank `NDims`, strided [`TensorLayout`] `L`, and flat storage length
/// `BufLen` live exclusively in the type system; at runtime a `Tensor` stores
/// only one `BufferStorage::Data<BufLen, B>` (a single `NonNull<f32>`).
///
/// `B` defaults to the owned [`Buffer`], so `Tensor<NDims, L, BufLen>` is the
/// owned tensor and `BorrowedTensor` names the borrowed one.
#[repr(transparent)]
pub struct Tensor<NDims, L, BufLen, B = Buffer<BufLen, f32>>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
{
    buf: BufferStorage::Data<BufLen, B>,
    _marker: PhantomData<(NDims, L)>,
}

/// Owned, zero-offset, row-major contiguous tensor of compile-time shape
/// `Shape`.
pub type ContiguousTensor<Shape> = Tensor<
    <Shape as TVec::Intro<Size::AsType>>::N,
    Contiguous<Shape>,
    Eval<ShapeNumel<Shape>>,
    Buffer<Eval<ShapeNumel<Shape>>, f32>,
>;

/// Borrowed tensor over storage borrowed for `'a`.
pub type BorrowedTensor<'a, NDims, L, BufLen> =
    Tensor<NDims, L, BufLen, BufferRef<'a, BufLen, f32>>;

impl<NDims, L, BufLen, B> Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
{
    /// Internal constructor wrapping a storage witness.
    #[inline]
    pub(crate) fn from_storage(buf: BufferStorage::Data<BufLen, B>) -> Self {
        Self {
            buf,
            _marker: PhantomData,
        }
    }

    /// Raw const pointer to element `0` of the backing storage.
    #[inline]
    pub fn as_ptr(&self) -> *const f32 {
        self.buf.as_ptr()
    }

    /// The entire backing storage as a shared slice of `BufLen` elements.
    ///
    /// This is the *physical* storage, not the logical view: a transposed,
    /// broadcast, or sliced tensor shares its whole backing buffer. Use
    /// [`crate::ops::to_contiguous`] for the logical elements in row-major
    /// order.
    #[inline]
    pub fn as_slice(&self) -> &[f32] {
        self.buf.as_slice()
    }

    /// Compile-time capacity of the backing storage (`BufLen`, always `>= 1`).
    #[inline]
    pub fn buffer_len(&self) -> usize {
        self.buf.len()
    }

    /// Sum of every element of the backing storage.
    ///
    /// Like [`Tensor::as_slice`] this is a storage-level operation, so it sums
    /// the whole physical buffer rather than the logical view.
    #[inline]
    pub fn sum(&self) -> f32 {
        self.buf.sum()
    }

    /// The compile-time storage witness as a heterogeneous
    /// `&dyn BufferStorage::AsDynTrait<BufLen>` view.
    #[inline]
    pub fn as_dyn(&self) -> &dyn BufferStorage::AsDynTrait<BufLen> {
        &self.buf
    }

    /// Borrows this tensor as a [`BorrowedTensor`] over the same storage.
    ///
    /// The re-borrow is a safe `BufferStorage::as_ref_storage` call — no
    /// pointer round-trip and no `unsafe`.
    #[inline]
    pub fn as_borrowed(&self) -> BorrowedTensor<'_, NDims, L, BufLen> {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }

    /// The [`SafeIndex`] of compile-time coordinate `C` in the backing storage.
    ///
    /// `CoordToFlatIdx` builds the bounded index constructively, and the
    /// `DimIdx::Value` bound proves that index lies inside
    /// the backing storage, so no runtime comparison can appear.
    ///
    /// # Compile-time coordinate checking
    ///
    /// A coordinate that leaves the tensor's shape fails at compile time:
    ///
    /// ```compile_fail
    /// use du_t3_example_tensor::{ContiguousTensor, Coord, Shape2, Size};
    ///
    /// type Two = Size::lit!(2);
    /// type Three = Size::lit!(3);
    ///
    /// let t = ContiguousTensor::<Shape2<Two, Three>>::zeros();
    /// let _ = t.get::<Coord::lit![2 below 2, 0 below 3]>();
    /// ```
    ///
    /// A coordinate whose rank disagrees with the tensor's rank fails too:
    ///
    /// ```compile_fail
    /// use du_t3_example_tensor::{ContiguousTensor, Coord, Shape2, Size};
    ///
    /// type Two = Size::lit!(2);
    /// type Three = Size::lit!(3);
    ///
    /// let t = ContiguousTensor::<Shape2<Two, Three>>::zeros();
    /// let _ = t.get::<Coord::lit![0 below 2]>();
    /// ```
    #[inline]
    pub fn index_of<C>(&self) -> SafeIndex<BufLen>
    where
        C: Coord::Value<
            __NF: Coord::Canonical<
                N: IsDefEq<NDims>,
                Shape: IsDefEq<TensorLayout::Shape<NDims, L>>,
            >,
        >,
        CoordToFlatIdx<NDims, L, BufLen, C>:
            DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
        DimIdx::ToUSize<CoordToFlatIdx<NDims, L, BufLen, C>>: USize::Value,
    {
        SafeIndex::from_dim_idx::<CoordToFlatIdx<NDims, L, BufLen, C>>()
    }

    /// Zero-bounds-check element lookup at compile-time coordinate `C`.
    ///
    /// This is literally `&self[self.index_of::<C>()]`.
    #[inline]
    pub fn get<C>(&self) -> &f32
    where
        C: Coord::Value<
            __NF: Coord::Canonical<
                N: IsDefEq<NDims>,
                Shape: IsDefEq<TensorLayout::Shape<NDims, L>>,
            >,
        >,
        CoordToFlatIdx<NDims, L, BufLen, C>:
            DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
        DimIdx::ToUSize<CoordToFlatIdx<NDims, L, BufLen, C>>: USize::Value,
    {
        &self[self.index_of::<C>()]
    }

    /// Every logical coordinate of this view in row-major order as
    /// [`SafeIndex`]es below `BufLen`.
    ///
    /// Statically requires `Cosize(L) <= BufLen`, so every yielded offset is
    /// addressable.
    #[inline]
    pub fn layout_span(&self) -> LayoutSpan<NDims, L, BufLen>
    where
        LayoutToRuntime<NDims, L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>,
    {
        LayoutSpan::new()
    }

    /// O(1) zero-copy transpose of the same storage with axes and strides
    /// reversed at compile time.
    #[inline]
    pub fn transpose(
        &self,
    ) -> BorrowedTensor<'_, NDims, TensorLayout::Transpose<NDims, L>, BufLen>
    where
        TensorLayout::Transpose<NDims, L>: TensorLayout::Value<NDims>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }

    /// O(1) zero-copy leading broadcast prepending a new axis of extent `D`
    /// and stride `0`.
    #[inline]
    pub fn broadcast_prepend<D: Size::Value>(
        &self,
    ) -> BorrowedTensor<
        '_,
        TNat::Succ<NDims>,
        TensorLayout::BroadcastPrepend<NDims, L, D>,
        BufLen,
    >
    where
        TensorLayout::BroadcastPrepend<NDims, L, D>: TensorLayout::Value<TNat::Succ<NDims>>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }
}

impl<L, BufLen, B> Tensor<TNat::lit!(2), L, BufLen, B>
where
    L: TensorLayout::Value<TNat::lit!(2)>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
{
    /// The elements of row `row` in logical order.
    ///
    /// Requires `RowExtent<L> == R` (so `row: SafeAxisIdx<R>` is in bounds)
    /// and `Cosize(L) <= BufLen`.
    #[inline]
    pub fn row_span<R>(&self, row: SafeAxisIdx<R>) -> AxisSpan<BufLen>
    where
        R: Size::Value,
        RowExtent<L>: IsDefEq<R>,
        LayoutToRuntime<TNat::lit!(2), L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), L>, BufLen>: IsDefEq<TBool::True>,
    {
        AxisSpan::row_by_extent::<R, L>(row)
    }

    /// The elements of column `col` in logical order.
    ///
    /// Requires `ColExtent<L> == C` (so `col: SafeAxisIdx<C>` is in bounds)
    /// and `Cosize(L) <= BufLen`.
    #[inline]
    pub fn col_span<C>(&self, col: SafeAxisIdx<C>) -> AxisSpan<BufLen>
    where
        C: Size::Value,
        ColExtent<L>: IsDefEq<C>,
        LayoutToRuntime<TNat::lit!(2), L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), L>, BufLen>: IsDefEq<TBool::True>,
    {
        AxisSpan::col_by_extent::<C, L>(col)
    }
}

impl<K, L, BufLen, B> Tensor<TNat::Succ<K>, L, BufLen, B>
where
    K: TNat::Value,
    L: TensorLayout::Value<TNat::Succ<K>>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
{
    /// O(1) zero-copy slice fixing axis `0` to bounded index `Idx`, dropping
    /// the leading axis and advancing the compile-time `Offset`.
    #[inline]
    pub fn slice_axis0<Idx>(&self) -> BorrowedTensor<'_, K, SliceAxis0<K, L, Idx>, BufLen>
    where
        SizeHead<K, TensorLayout::Shape<TNat::Succ<K>, L>>: Size::Value,
        Idx: DimIdx::Value<
            __NF: DimIdx::Canonical<
                S: IsDefEq<SizeHead<K, TensorLayout::Shape<TNat::Succ<K>, L>>>,
            >,
        >,
        SliceAxis0<K, L, Idx>: TensorLayout::Value<K>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }
}

impl<NDims, L, BufLen> Tensor<NDims, L, BufLen, Buffer<BufLen, f32>>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    Size::ToUSize<BufLen>: USize::Value,
    Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>,
{
    /// Allocates a tensor whose backing storage is filled with `value`.
    ///
    /// # Compile-time storage checking
    ///
    /// The `Size::Le<Cosize, BufLen>: IsDefEq<TBool::True>` obligation is
    /// the compile-time form of `Cosize(L) <= BufLen`: claiming a two-element
    /// storage for a `[2, 3]` layout does not compile.
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_tensor::{Contiguous, Shape2, Size, Tensor};
    ///
    /// type Two = Size::lit!(2);
    /// type Three = Size::lit!(3);
    /// type L23 = Contiguous<Shape2<Two, Three>>;
    ///
    /// let _ = Tensor::<TNat::lit!(2), L23, Size::lit!(2)>::filled(0.0);
    /// ```
    pub fn filled(value: f32) -> Self {
        Self::from_storage(BufferStorage::Data::new(Buffer::filled(value)))
    }

    /// Allocates a zero-filled tensor.
    pub fn zeros() -> Self {
        Self::filled(0.0)
    }

    /// Allocates a tensor whose backing storage slots `0..BufLen` are
    /// initialized with `f(i)`.
    pub fn from_fn(f: impl FnMut(usize) -> f32) -> Self {
        Self::from_storage(BufferStorage::Data::new(Buffer::from_fn(f)))
    }

    /// Validates `data.len() == BufLen` at the runtime boundary and moves the
    /// elements into a compile-time-verified tensor.
    pub fn from_vec(data: Vec<f32>) -> Result<Self, String> {
        Buffer::from_vec(data).map(|buf| Self::from_storage(BufferStorage::Data::new(buf)))
    }

    /// Validates `slice.len() == BufLen` at the runtime boundary and clones the
    /// elements into a compile-time-verified tensor.
    pub fn from_slice(slice: &[f32]) -> Result<Self, String> {
        Buffer::from_slice(slice).map(|buf| Self::from_storage(BufferStorage::Data::new(buf)))
    }

    /// The backing storage as a mutable slice of `BufLen` elements.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [f32] {
        self.buf.as_inner_mut().as_mut_slice()
    }

    /// Zero-bounds-check mutable element lookup at compile-time coordinate `C`.
    ///
    /// This indexes the tensor with `self.index_of::<C>()` (the index is bound
    /// to a local first, so the borrow of `self` ends before the mutable one).
    #[inline]
    pub fn get_mut<C>(&mut self) -> &mut f32
    where
        C: Coord::Value<
            __NF: Coord::Canonical<
                N: IsDefEq<NDims>,
                Shape: IsDefEq<TensorLayout::Shape<NDims, L>>,
            >,
        >,
        CoordToFlatIdx<NDims, L, BufLen, C>:
            DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
        DimIdx::ToUSize<CoordToFlatIdx<NDims, L, BufLen, C>>: USize::Value,
    {
        let index = self.index_of::<C>();
        &mut self[index]
    }

    /// O(1) zero-copy consuming transpose transferring ownership of the
    /// backing storage into a transposed tensor.
    #[inline]
    pub fn into_transposed(
        self,
    ) -> Tensor<NDims, TensorLayout::Transpose<NDims, L>, BufLen, Buffer<BufLen, f32>>
    where
        TensorLayout::Transpose<NDims, L>: TensorLayout::Value<NDims>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.into_inner()))
    }

    /// O(1) zero-copy reshape transferring ownership of the backing storage
    /// into a contiguous tensor of shape `NewShape`.
    ///
    /// Statically requires that the current layout is contiguous
    /// (`IsContiguous<L> == True`), that the element count is preserved
    /// (`Numel<L> == ShapeNumel<NewShape>`), and that the new shape fits the
    /// existing storage (`ShapeNumel<NewShape> <= BufLen`).
    ///
    /// # Compile-time reshape invariants
    ///
    /// Reshaping `[2, 3]` (6 elements) into `[2, 4]` (8 elements) fails at
    /// compile time:
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_tensor::{ContiguousTensor, Shape2, Size};
    ///
    /// type Two = Size::lit!(2);
    /// type Three = Size::lit!(3);
    /// type Four = Size::lit!(4);
    ///
    /// let t = ContiguousTensor::<Shape2<Two, Three>>::zeros();
    /// let _ = t.reshape::<TNat::lit!(2), Shape2<Two, Four>>();
    /// ```
    ///
    /// Reshaping a non-contiguous transposed `[2, 3]` tensor fails at compile
    /// time even when the element count matches:
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_tensor::{ContiguousTensor, Shape1, Shape2, Size};
    ///
    /// type Two = Size::lit!(2);
    /// type Three = Size::lit!(3);
    /// type Six = Size::lit!(6);
    ///
    /// let t = ContiguousTensor::<Shape2<Two, Three>>::zeros().into_transposed();
    /// let _ = t.reshape::<TNat::lit!(1), Shape1<Six>>();
    /// ```
    #[inline]
    pub fn reshape<NewNDims, NewShape>(
        self,
    ) -> Tensor<NewNDims, Contiguous<NewShape>, BufLen, Buffer<BufLen, f32>>
    where
        NewNDims: TNat::Canonical,
        NewShape: TVec::Value<
            Size::AsType,
            __NF: TVec::Canonical<Size::AsType, N: IsDefEq<NewNDims>>,
        >,
        RowMajorStrides<NewShape>: TVec::Value<
            TNat::AsType,
            __NF: TVec::Canonical<TNat::AsType, N: IsDefEq<NewNDims>>,
        >,
        TensorLayout::IsContiguous<NDims, L>: IsDefEq<TBool::True>,
        TensorLayout::Numel<NDims, L>: IsDefEq<ShapeNumel<NewShape>>,
        ShapeNumel<NewShape>: Size::Value,
        Contiguous<NewShape>: TensorLayout::Value<NewNDims>,
        Size::Le<ShapeNumel<NewShape>, BufLen>: IsDefEq<TBool::True>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.into_inner()))
    }
}

impl<NDims, L, BufLen, B> Index<SafeIndex<BufLen>> for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
{
    type Output = f32;

    #[inline]
    fn index(&self, idx: SafeIndex<BufLen>) -> &f32 {
        self.buf.get_idx(idx)
    }
}

impl<NDims, L, BufLen> IndexMut<SafeIndex<BufLen>>
    for Tensor<NDims, L, BufLen, Buffer<BufLen, f32>>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    Size::ToUSize<BufLen>: USize::Value,
{
    #[inline]
    fn index_mut(&mut self, idx: SafeIndex<BufLen>) -> &mut f32 {
        &mut self.buf.as_inner_mut()[idx]
    }
}

impl<NDims, L, BufLen, B> Clone for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen> + Clone,
    Size::ToUSize<BufLen>: USize::Value,
{
    fn clone(&self) -> Self {
        Self::from_storage(BufferStorage::Data::new(self.buf.as_inner().clone()))
    }
}

impl<NDims, L, BufLen, B> fmt::Debug for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tensor")
            .field("len", &self.buffer_len())
            .field("storage", &self.as_slice())
            .finish()
    }
}

impl<NDims, L, BufLen, B> PartialEq for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
    B: BufferStorage::Interface<BufLen>,
    Size::ToUSize<BufLen>: USize::Value,
    LayoutToRuntime<NDims, L>: RuntimeLayout::Value,
    Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>,
{
    /// Compares the *logical* elements of the two tensors through the layout
    /// algebra, never the raw backing buffers.
    ///
    /// Two tensors that share one storage but expose different views (for
    /// example a `[2, 3]` matrix and its `[3, 2]` transpose) compare by the
    /// elements they present, so a sliced or strided tensor is never mistaken
    /// for a contiguous one. The comparison walks
    /// [`Tensor::layout_span`], so it is entirely `safe` code.
    fn eq(&self, other: &Self) -> bool {
        self.layout_span().all(|idx| self[idx] == other[idx])
    }
}
