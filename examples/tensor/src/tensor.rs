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

use crate::buffer::BufferStorage::AsTrait as _;
use crate::buffer::{Buffer, BufferRef, BufferStorage};
use crate::index::{Coord, DimIdx};
use crate::layout::{
    Contiguous, CoordToFlatIdx, LayoutToRuntime, ShapeNumel, SizeHead, SliceAxis0, TensorLayout,
};
use crate::size::Size;
use crate::span::{AxisSpan, LayoutSpan, SafeAxisIdx, SafeIndex};
use crate::Shape2;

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
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
{
    buf: BufferStorage::Data<BufLen, B>,
    _marker: PhantomData<(NDims, L)>,
}

/// Owned, zero-offset, row-major contiguous tensor of compile-time shape
/// `Shape`.
pub type ContiguousTensor<Shape> = Tensor<
    <Shape as TVec::HasElim<Size::AsType>>::N,
    Contiguous::Call<Shape>,
    ShapeNumel::Call<Shape>,
    Buffer<ShapeNumel::Call<Shape>, f32>,
>;

/// Borrowed tensor over storage borrowed for `'a`.
pub type BorrowedTensor<'a, NDims, L, BufLen> =
    Tensor<NDims, L, BufLen, BufferRef<'a, BufLen, f32>>;

impl<NDims, L, BufLen, B> Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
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
    /// `DimIdx::AsTrait<S = BufLen>` obligation proves that index lies inside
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
        C: Coord::AsTrait<N = NDims, Shape = TensorLayout::Shape<NDims, L>>,
        (): CoordToFlatIdx::CanCall<NDims, L, BufLen, C>,
        CoordToFlatIdx::Call<NDims, L, BufLen, C>: DimIdx::AsTrait<S = BufLen>,
        (): DimIdx::ToUSize::CanCall<CoordToFlatIdx::Call<NDims, L, BufLen, C>>,
    {
        SafeIndex::from_dim_idx::<CoordToFlatIdx::Call<NDims, L, BufLen, C>>()
    }

    /// Zero-bounds-check element lookup at compile-time coordinate `C`.
    ///
    /// This is literally `&self[self.index_of::<C>()]`.
    #[inline]
    pub fn get<C>(&self) -> &f32
    where
        C: Coord::AsTrait<N = NDims, Shape = TensorLayout::Shape<NDims, L>>,
        (): CoordToFlatIdx::CanCall<NDims, L, BufLen, C>,
        CoordToFlatIdx::Call<NDims, L, BufLen, C>: DimIdx::AsTrait<S = BufLen>,
        (): DimIdx::ToUSize::CanCall<CoordToFlatIdx::Call<NDims, L, BufLen, C>>,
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
        (): LayoutToRuntime::CanCall<NDims, L>,
        (): TensorLayout::Cosize::CanCall<NDims, L>,
        (): Size::Le::CanCall<TensorLayout::Cosize::Call<NDims, L>, BufLen>,
        Size::Le::Call<TensorLayout::Cosize::Call<NDims, L>, BufLen>: IsDefEq<TBool::True>,
    {
        LayoutSpan::new()
    }

    /// O(1) zero-copy transpose of the same storage with axes and strides
    /// reversed at compile time.
    #[inline]
    pub fn transpose(
        &self,
    ) -> BorrowedTensor<'_, NDims, TensorLayout::Transpose::Call<NDims, L>, BufLen>
    where
        (): TensorLayout::Transpose::CanCall<NDims, L>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }

    /// O(1) zero-copy leading broadcast prepending a new axis of extent `D`
    /// and stride `0`.
    #[inline]
    pub fn broadcast_prepend<D: Size::AsTrait>(
        &self,
    ) -> BorrowedTensor<
        '_,
        TNat::Succ<NDims>,
        TensorLayout::BroadcastPrepend::Call<NDims, L, D>,
        BufLen,
    >
    where
        (): TensorLayout::BroadcastPrepend::CanCall<NDims, L, D>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }
}

impl<L, BufLen, B> Tensor<TNat::lit!(2), L, BufLen, B>
where
    L: TensorLayout::AsTrait<TNat::lit!(2)>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
{
    /// The elements of row `row` in logical order.
    ///
    /// Naming the full shape as `Shape2<R, C>` proves both that `row` is in
    /// bounds (`row: SafeAxisIdx<R>`) and that the row's elements are
    /// addressable (`Cosize(L) <= BufLen`).
    #[inline]
    pub fn row_span<R, C>(&self, row: SafeAxisIdx<R>) -> AxisSpan<BufLen>
    where
        R: Size::AsTrait,
        C: Size::AsTrait,
        L: TensorLayout::AsTrait<TNat::lit!(2), Shape = Shape2<R, C>>,
        (): LayoutToRuntime::CanCall<TNat::lit!(2), L>,
        (): TensorLayout::Cosize::CanCall<TNat::lit!(2), L>,
        (): Size::Le::CanCall<TensorLayout::Cosize::Call<TNat::lit!(2), L>, BufLen>,
        Size::Le::Call<TensorLayout::Cosize::Call<TNat::lit!(2), L>, BufLen>:
            IsDefEq<TBool::True>,
    {
        AxisSpan::row::<R, C, L>(row)
    }

    /// The elements of column `col` in logical order.
    ///
    /// Naming the full shape as `Shape2<R, C>` proves both that `col` is in
    /// bounds (`col: SafeAxisIdx<C>`) and that the column's elements are
    /// addressable (`Cosize(L) <= BufLen`).
    #[inline]
    pub fn col_span<R, C>(&self, col: SafeAxisIdx<C>) -> AxisSpan<BufLen>
    where
        R: Size::AsTrait,
        C: Size::AsTrait,
        L: TensorLayout::AsTrait<TNat::lit!(2), Shape = Shape2<R, C>>,
        (): LayoutToRuntime::CanCall<TNat::lit!(2), L>,
        (): TensorLayout::Cosize::CanCall<TNat::lit!(2), L>,
        (): Size::Le::CanCall<TensorLayout::Cosize::Call<TNat::lit!(2), L>, BufLen>,
        Size::Le::Call<TensorLayout::Cosize::Call<TNat::lit!(2), L>, BufLen>:
            IsDefEq<TBool::True>,
    {
        AxisSpan::col::<R, C, L>(col)
    }
}

impl<K, L, BufLen, B> Tensor<TNat::Succ<K>, L, BufLen, B>
where
    K: TNat::AsTrait,
    L: TensorLayout::AsTrait<TNat::Succ<K>>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
{
    /// O(1) zero-copy slice fixing axis `0` to bounded index `Idx`, dropping
    /// the leading axis and advancing the compile-time `Offset`.
    #[inline]
    pub fn slice_axis0<Idx>(&self) -> BorrowedTensor<'_, K, SliceAxis0::Call<K, L, Idx>, BufLen>
    where
        (): SizeHead::CanCall<K, TensorLayout::Shape<TNat::Succ<K>, L>>,
        Idx: DimIdx::AsTrait<S = SizeHead::Call<K, TensorLayout::Shape<TNat::Succ<K>, L>>>,
        (): SliceAxis0::CanCall<K, L, Idx>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.as_ref_storage()))
    }
}

impl<NDims, L, BufLen> Tensor<NDims, L, BufLen, Buffer<BufLen, f32>>
where
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    (): Size::ToUSize::CanCall<BufLen>,
    (): TensorLayout::Cosize::CanCall<NDims, L>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<NDims, L>, BufLen>,
    Size::Le::Call<TensorLayout::Cosize::Call<NDims, L>, BufLen>: IsDefEq<TBool::True>,
{
    /// Allocates a tensor whose backing storage is filled with `value`.
    ///
    /// # Compile-time storage checking
    ///
    /// The `Size::Le::Call<Cosize, BufLen>: IsDefEq<TBool::True>` obligation is
    /// the compile-time form of `Cosize(L) <= BufLen`: claiming a two-element
    /// storage for a `[2, 3]` layout does not compile.
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_tensor::{Contiguous, Shape2, Size, Tensor};
    ///
    /// type Two = Size::lit!(2);
    /// type Three = Size::lit!(3);
    /// type L23 = Contiguous::Call<Shape2<Two, Three>>;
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
        C: Coord::AsTrait<N = NDims, Shape = TensorLayout::Shape<NDims, L>>,
        (): CoordToFlatIdx::CanCall<NDims, L, BufLen, C>,
        CoordToFlatIdx::Call<NDims, L, BufLen, C>: DimIdx::AsTrait<S = BufLen>,
        (): DimIdx::ToUSize::CanCall<CoordToFlatIdx::Call<NDims, L, BufLen, C>>,
    {
        let index = self.index_of::<C>();
        &mut self[index]
    }

    /// O(1) zero-copy consuming transpose transferring ownership of the
    /// backing storage into a transposed tensor.
    #[inline]
    pub fn into_transposed(
        self,
    ) -> Tensor<NDims, TensorLayout::Transpose::Call<NDims, L>, BufLen, Buffer<BufLen, f32>>
    where
        (): TensorLayout::Transpose::CanCall<NDims, L>,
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
    ) -> Tensor<NewNDims, Contiguous::Call<NewShape>, BufLen, Buffer<BufLen, f32>>
    where
        NewNDims: TNat::AsTrait,
        NewShape: TVec::AsTrait<Size::AsType, N = NewNDims>,
        (): TensorLayout::IsContiguous::CanCall<NDims, L>,
        TensorLayout::IsContiguous::Call<NDims, L>: IsDefEq<TBool::True>,
        (): TensorLayout::Numel::CanCall<NDims, L>,
        (): ShapeNumel::CanCall<NewShape>,
        TensorLayout::Numel::Call<NDims, L>: IsDefEq<ShapeNumel::Call<NewShape>>,
        (): Contiguous::CanCall<NewShape>,
        (): Size::Le::CanCall<ShapeNumel::Call<NewShape>, BufLen>,
        Size::Le::Call<ShapeNumel::Call<NewShape>, BufLen>: IsDefEq<TBool::True>,
    {
        Tensor::from_storage(BufferStorage::Data::new(self.buf.into_inner()))
    }
}

impl<NDims, L, BufLen, B> Index<SafeIndex<BufLen>> for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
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
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    (): Size::ToUSize::CanCall<BufLen>,
{
    #[inline]
    fn index_mut(&mut self, idx: SafeIndex<BufLen>) -> &mut f32 {
        &mut self.buf.as_inner_mut()[idx]
    }
}

impl<NDims, L, BufLen, B> Clone for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen> + Clone,
    (): Size::ToUSize::CanCall<BufLen>,
{
    fn clone(&self) -> Self {
        Self::from_storage(BufferStorage::Data::new(self.buf.as_inner().clone()))
    }
}

impl<NDims, L, BufLen, B> fmt::Debug for Tensor<NDims, L, BufLen, B>
where
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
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
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
    (): LayoutToRuntime::CanCall<NDims, L>,
    (): TensorLayout::Cosize::CanCall<NDims, L>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<NDims, L>, BufLen>,
    Size::Le::Call<TensorLayout::Cosize::Call<NDims, L>, BufLen>: IsDefEq<TBool::True>,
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
