//! The "friends" module of the crate: the unforgeable [`SafeIndex`] capability
//! plus every span iterator built on top of it.
//!
//! Only this module can mint a [`SafeIndex`] (its `raw` field is private and no
//! constructor leaves the module), so holding one is proof that a flat storage
//! offset was produced by a `du-t3`-checked path. That is what lets
//! [`crate::buffer`] perform its one unchecked pointer addition, and what lets
//! [`crate::tensor`] and [`crate::ops`] stay entirely inside `safe` Rust.

du_t3::setup!();
use core::fmt;
use core::marker::PhantomData;

use du_t3::std::{TBool, TNat};

use crate::Shape2;
use crate::index::{DimIdx, idx_of};
use crate::layout::{ColExtent, LayoutToRuntime, RowExtent, RuntimeLayout, TensorLayout};
use crate::size::{Size, USize, len_of};

/// Builds a [`SafeIndex`] from a compile-time literal index.
///
/// `safe_idx!(2 below 6)` is the offset `2` proven to lie below the positive
/// dimension `Size::lit!(6)`. The macro is emitted on the `DimIdx` domain (the
/// only place `du_t3::program!` puts `macro_rules!` items) and re-exported here
/// next to the type it constructs, so `use du_t3_example_tensor::safe_idx;`
/// suffices.
pub use crate::index::DimIdx::safe_idx;

/// A flat storage offset statically proven to lie below the positive dimension
/// `N`.
///
/// The representation is a single `usize`. The field is private and no
/// `pub(crate)` constructor exists: only the span iterators in this module
/// build a `SafeIndex`, so a value of this type is a capability licensing one
/// unchecked pointer offset in [`crate::buffer`].
///
/// `Clone`, `Copy`, `Debug`, `PartialEq`, and `Eq` are implemented by hand
/// rather than derived, because deriving through `PhantomData<N>` would demand
/// `N: Copy + Debug + PartialEq`, which type-level `Size` terms do not satisfy.
///
/// ```compile_fail
/// use du_t3_example_tensor::size::Size;
/// use du_t3_example_tensor::span::SafeIndex;
///
/// let forged = SafeIndex::<Size::lit!(6)> { raw: 0, _cap: core::marker::PhantomData };
/// ```
pub struct SafeIndex<N: Size::Value> {
    raw: usize,
    _cap: PhantomData<N>,
}

impl<N: Size::Value> Clone for SafeIndex<N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N: Size::Value> Copy for SafeIndex<N> {}

impl<N: Size::Value> fmt::Debug for SafeIndex<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SafeIndex").field(&self.raw).finish()
    }
}

impl<N: Size::Value> PartialEq for SafeIndex<N> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<N: Size::Value> Eq for SafeIndex<N> {}

impl<N: Size::Value> SafeIndex<N> {
    /// The offset in elements from the base of the storage.
    #[inline]
    pub const fn as_usize(self) -> usize {
        self.raw
    }

    /// Lifts a compile-time bounded index `I: DimIdx<S = N>` into a
    /// [`SafeIndex<N>`].
    ///
    /// `I`'s bound is *definitionally* `N`, so the offset is inside the storage
    /// of capacity `N` by construction.
    #[inline]
    pub fn from_dim_idx<I>() -> Self
    where
        I: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<N>>>,
        DimIdx::ToUSize<I>: USize::Value,
    {
        Self {
            raw: idx_of::<I>(),
            _cap: PhantomData,
        }
    }
}

/// Maps a logical row-major index `flat` into a strided storage offset using
/// runtime `shape`, `strides`, and base `offset`.
#[inline]
fn strided_offset(
    flat: usize,
    shape: &[usize],
    strides: &[usize],
    offset: usize,
) -> usize {
    let mut rem = flat;
    let mut acc = offset;
    for axis in (0..shape.len()).rev() {
        let dim = shape[axis];
        let coord = rem % dim;
        rem /= dim;
        acc += coord * strides[axis];
    }
    acc
}

/// An inclusive, compile-time-bounded range `Start..=End` of [`SafeIndex`]es
/// below `BufLen`.
///
/// `Span::new` statically proves `Start <= End`:
///
/// ```compile_fail
/// use du_t3_example_tensor::index::DimIdx;
/// use du_t3_example_tensor::size::Size;
/// use du_t3_example_tensor::span::Span;
///
/// let reversed = Span::<
///     DimIdx::lit!(4 below 6),
///     DimIdx::lit!(1 below 6),
///     Size::lit!(6),
/// >::new();
/// ```
pub struct Span<Start, End, BufLen> {
    next: usize,
    end: usize,
    _cap: PhantomData<(Start, End, BufLen)>,
}

impl<Start, End, BufLen> Span<Start, End, BufLen>
where
    Start: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
    End: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
    BufLen: Size::Value,
{
    /// Builds the span, requiring `Start <= End` as a definitional equality on
    /// the [`DimIdx::InOrder`] ordering judgement.
    #[inline]
    pub fn new() -> Self
    where
        DimIdx::ToUSize<Start>: USize::Value,
        DimIdx::ToUSize<End>: USize::Value,
        DimIdx::InOrder<Start, End, BufLen>: IsDefEq<TBool::True>,
    {
        Self {
            next: idx_of::<Start>(),
            end: idx_of::<End>(),
            _cap: PhantomData,
        }
    }
}

impl<Start, End, BufLen> Iterator for Span<Start, End, BufLen>
where
    Start: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
    End: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
    BufLen: Size::Value,
{
    type Item = SafeIndex<BufLen>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.next <= self.end {
            let raw = self.next;
            self.next += 1;
            Some(SafeIndex {
                raw,
                _cap: PhantomData,
            })
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<Start, End, BufLen> ExactSizeIterator for Span<Start, End, BufLen>
where
    Start: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
    End: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<BufLen>>>,
    BufLen: Size::Value,
{
    fn len(&self) -> usize {
        (self.end + 1).saturating_sub(self.next)
    }
}

/// An iterator over every logical coordinate of the strided layout `L` (rank
/// `NDims`) in row-major order, yielding the corresponding [`SafeIndex`]es
/// below `BufLen`.
///
/// `LayoutSpan::new` statically requires `Cosize(L) <= BufLen`, the side
/// condition that makes every yielded offset addressable.
pub struct LayoutSpan<NDims, L, BufLen> {
    flat: usize,
    numel: usize,
    shape: Vec<usize>,
    strides: Vec<usize>,
    offset: usize,
    _cap: PhantomData<(NDims, L, BufLen)>,
}

impl<NDims, L, BufLen> LayoutSpan<NDims, L, BufLen>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
{
    /// Builds the span from the layout's runtime shape, strides, and offset.
    #[inline]
    pub fn new() -> Self
    where
        LayoutToRuntime<NDims, L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>,
    {
        let shape = <LayoutToRuntime<NDims, L> as RuntimeLayout::Value>::shape();
        let strides = <LayoutToRuntime<NDims, L> as RuntimeLayout::Value>::strides();
        let offset = <LayoutToRuntime<NDims, L> as RuntimeLayout::Value>::offset();
        let numel = shape.iter().product();
        Self {
            flat: 0,
            numel,
            shape,
            strides,
            offset,
            _cap: PhantomData,
        }
    }
}

impl<NDims, L, BufLen> Iterator for LayoutSpan<NDims, L, BufLen>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
{
    type Item = SafeIndex<BufLen>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.flat < self.numel {
            let raw = strided_offset(self.flat, &self.shape, &self.strides, self.offset);
            self.flat += 1;
            Some(SafeIndex {
                raw,
                _cap: PhantomData,
            })
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<NDims, L, BufLen> ExactSizeIterator for LayoutSpan<NDims, L, BufLen>
where
    NDims: TNat::Value,
    L: TensorLayout::Value<NDims>,
    BufLen: Size::Value,
{
    fn len(&self) -> usize {
        self.numel - self.flat
    }
}

/// An axis position statically below the positive dimension `D`.
///
/// Like [`SafeIndex`] this type is unforgeable outside the span iterators: it
/// is minted exclusively by [`DimSpan::<D>`], so a `SafeAxisIdx<D>` is proof
/// that an axis coordinate lies in `0 .. D`.
pub struct SafeAxisIdx<D: Size::Value> {
    raw: usize,
    _cap: PhantomData<D>,
}

impl<D: Size::Value> Clone for SafeAxisIdx<D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<D: Size::Value> Copy for SafeAxisIdx<D> {}

impl<D: Size::Value> fmt::Debug for SafeAxisIdx<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SafeAxisIdx").field(&self.raw).finish()
    }
}

impl<D: Size::Value> PartialEq for SafeAxisIdx<D> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<D: Size::Value> Eq for SafeAxisIdx<D> {}

impl<D: Size::Value> SafeAxisIdx<D> {
    /// The axis coordinate (`0 .. D`).
    #[inline]
    pub const fn as_usize(self) -> usize {
        self.raw
    }
}

/// An iterator over `0 .. D` yielding unforgeable [`SafeAxisIdx`]es.
pub struct DimSpan<D: Size::Value> {
    pos: usize,
    end: usize,
    _cap: PhantomData<D>,
}

impl<D: Size::Value> DimSpan<D> {
    /// Builds the span over `0 .. D`.
    #[inline]
    pub fn new() -> Self
    where
        Size::ToUSize<D>: USize::Value,
    {
        Self {
            pos: 0,
            end: len_of::<D>(),
            _cap: PhantomData,
        }
    }
}

impl<D: Size::Value> Iterator for DimSpan<D> {
    type Item = SafeAxisIdx<D>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos < self.end {
            let raw = self.pos;
            self.pos += 1;
            Some(SafeAxisIdx {
                raw,
                _cap: PhantomData,
            })
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<D: Size::Value> ExactSizeIterator for DimSpan<D> {
    fn len(&self) -> usize {
        self.end - self.pos
    }
}

/// An iterator over the [`SafeIndex`]es of one row or one column of a rank-2
/// strided layout, in logical order.
pub struct AxisSpan<BufLen: Size::Value> {
    base: usize,
    step: usize,
    count: usize,
    pos: usize,
    _cap: PhantomData<BufLen>,
}

impl<BufLen: Size::Value> AxisSpan<BufLen> {
    /// Internal constructor from an already-proven base offset, element stride,
    /// and element count.
    #[inline]
    fn from_strided(base: usize, step: usize, count: usize) -> Self {
        Self {
            base,
            step,
            count,
            pos: 0,
            _cap: PhantomData,
        }
    }

    /// Iterates the row `row` of the rank-2 layout `L` (shape `[R, C]`).
    ///
    /// Statically requires `row < R` (`row: SafeAxisIdx<R>`), that `L`'s shape
    /// is `[R, C]`, and that `Cosize(L) <= BufLen`.
    #[inline]
    pub fn row<R, C, L>(row: SafeAxisIdx<R>) -> Self
    where
        R: Size::Value,
        C: Size::Value,
        L: TensorLayout::Value<TNat::lit!(2)>,
        TensorLayout::Shape<TNat::lit!(2), L>: IsDefEq<Shape2<R, C>>,
        LayoutToRuntime<TNat::lit!(2), L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), L>, BufLen>: IsDefEq<TBool::True>,
    {
        let shape = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::shape();
        let strides = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::strides();
        let offset = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::offset();
        Self::from_strided(
            offset + row.as_usize() * strides[0],
            strides[1],
            shape[1],
        )
    }

    /// Iterates the column `col` of the rank-2 layout `L` (shape `[R, C]`).
    ///
    /// Statically requires `col < C` (`col: SafeAxisIdx<C>`), that `L`'s shape
    /// is `[R, C]`, and that `Cosize(L) <= BufLen`.
    #[inline]
    pub fn col<R, C, L>(col: SafeAxisIdx<C>) -> Self
    where
        R: Size::Value,
        C: Size::Value,
        L: TensorLayout::Value<TNat::lit!(2)>,
        TensorLayout::Shape<TNat::lit!(2), L>: IsDefEq<Shape2<R, C>>,
        LayoutToRuntime<TNat::lit!(2), L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), L>, BufLen>: IsDefEq<TBool::True>,
    {
        let shape = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::shape();
        let strides = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::strides();
        let offset = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::offset();
        Self::from_strided(
            offset + col.as_usize() * strides[1],
            strides[0],
            shape[0],
        )
    }

    /// Internal row-span helper keyed solely on the row extent `R`.
    #[inline]
    pub(crate) fn row_by_extent<R, L>(row: SafeAxisIdx<R>) -> Self
    where
        R: Size::Value,
        L: TensorLayout::Value<TNat::lit!(2)>,
        RowExtent<L>: IsDefEq<R>,
        LayoutToRuntime<TNat::lit!(2), L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), L>, BufLen>: IsDefEq<TBool::True>,
    {
        let shape = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::shape();
        let strides = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::strides();
        let offset = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::offset();
        Self::from_strided(
            offset + row.as_usize() * strides[0],
            strides[1],
            shape[1],
        )
    }

    /// Internal column-span helper keyed solely on the column extent `C`.
    #[inline]
    pub(crate) fn col_by_extent<C, L>(col: SafeAxisIdx<C>) -> Self
    where
        C: Size::Value,
        L: TensorLayout::Value<TNat::lit!(2)>,
        ColExtent<L>: IsDefEq<C>,
        LayoutToRuntime<TNat::lit!(2), L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), L>, BufLen>: IsDefEq<TBool::True>,
    {
        let shape = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::shape();
        let strides = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::strides();
        let offset = <LayoutToRuntime<TNat::lit!(2), L> as RuntimeLayout::Value>::offset();
        Self::from_strided(
            offset + col.as_usize() * strides[1],
            strides[0],
            shape[0],
        )
    }
}

impl<BufLen: Size::Value> Iterator for AxisSpan<BufLen> {
    type Item = SafeIndex<BufLen>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos < self.count {
            let raw = self.base + self.pos * self.step;
            self.pos += 1;
            Some(SafeIndex {
                raw,
                _cap: PhantomData,
            })
        } else {
            None
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.len();
        (len, Some(len))
    }
}

impl<BufLen: Size::Value> ExactSizeIterator for AxisSpan<BufLen> {
    fn len(&self) -> usize {
        self.count - self.pos
    }
}
