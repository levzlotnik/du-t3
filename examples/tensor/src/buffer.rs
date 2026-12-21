//! Pointer-sized C-style heap storage (`NonNull<T>`, zero stored length, zero
//! runtime bounds checks) whose capacity is fixed at compile time by a positive
//! [`Size`], together with the object-safe `BufferStorage` record that erases
//! owned and borrowed storage behind one [`crate::tensor::Tensor`].

du_t3::setup!();
use core::fmt;
use core::marker::PhantomData;
use core::mem::{self, size_of};
use core::ops::{Index, IndexMut};
use core::ptr::{self, NonNull};
use std::alloc::{Layout, alloc, dealloc, handle_alloc_error};

use crate::index::DimIdx;
use crate::size::{Size, USize, len_of};
use crate::span::SafeIndex;

du_t3::program! {
    /// Pointer-sized storage of exactly `N` `f32` elements (`N >= 1`).
    ///
    /// Every method is dyn-compatible, so `du_t3::program!` also emits
    /// `BufferStorage::AsDynTrait<N>`, an object-safe view over owned
    /// [`Buffer`]s, borrowed [`BufferRef`]s, and any other witness. `Tensor`
    /// stores one `BufferStorage::Data<N, B>`, which is why a single `Tensor`
    /// type covers both ownership modes at pointer size.
    zstruct BufferStorage<N: Size::Value> {
        /// Raw const pointer to element `0` of the storage.
        fn as_ptr(&self) -> *const f32;

        /// The whole storage as a shared slice of exactly `N` elements.
        fn as_slice(&self) -> &[f32];

        /// Zero-bounds-check element access at a [`SafeIndex`] below `N`.
        fn get_idx(&self, idx: SafeIndex<N>) -> &f32;

        /// Borrows the storage as a zero-copy [`BufferRef`] of `N` elements.
        ///
        /// This is a safe re-borrow of the storage the witness already owns, so
        /// callers never need an `unsafe` pointer round-trip.
        fn as_ref_storage(&self) -> BufferRef<'_, N, f32>;

        /// The element count, inherited by every witness from its slice.
        fn len(&self) -> usize {
            self.as_slice().len()
        }

        /// Sum of every element of the backing storage, inherited by every
        /// witness.
        fn sum(&self) -> f32 {
            self.as_slice().iter().copied().sum()
        }
    }
}

/// Stack guard that deallocates a non-ZST heap array on drop unless forgotten.
struct DeallocGuard<T> {
    ptr: NonNull<T>,
    len: usize,
}

impl<T> Drop for DeallocGuard<T> {
    fn drop(&mut self) {
        if size_of::<T>() != 0 {
            let layout = Layout::array::<T>(self.len)
                .expect("validated allocation layout cannot fail on deallocation");
            unsafe {
                dealloc(self.ptr.as_ptr().cast::<u8>(), layout);
            }
        }
    }
}

/// Panic-safe initialization guard: if a constructor callback panics after
/// writing `initialized` elements, those elements are dropped and the backing
/// allocation is freed before unwinding continues.
struct InitGuard<T> {
    ptr: NonNull<T>,
    len: usize,
    initialized: usize,
}

impl<T> Drop for InitGuard<T> {
    fn drop(&mut self) {
        let _dealloc = DeallocGuard {
            ptr: self.ptr,
            len: self.len,
        };
        unsafe {
            ptr::drop_in_place(ptr::slice_from_raw_parts_mut(
                self.ptr.as_ptr(),
                self.initialized,
            ));
        }
    }
}

/// Allocates uninitialized storage for `N` elements of `T`, returning
/// `NonNull::dangling()` for ZSTs.
///
/// `N: Size` is `One | Succ<S>`, so `N >= 1` holds by construction and no
/// positivity check is needed (or possible) here.
fn alloc_raw<N: Size::Value, T>() -> NonNull<T>
where
    Size::ToUSize<N>: USize::Value,
{
    if size_of::<T>() == 0 {
        return NonNull::dangling();
    }
    let layout = Layout::array::<T>(len_of::<N>()).expect("buffer allocation layout overflow");
    let raw = unsafe { alloc(layout) };
    NonNull::new(raw.cast::<T>()).unwrap_or_else(|| handle_alloc_error(layout))
}

/// Owned, pointer-sized heap buffer of exactly `N` elements (`N >= 1`).
///
/// At runtime a `Buffer<N, T>` stores only a single `NonNull<T>` (8 bytes on
/// 64-bit targets) — no length, no capacity, and no runtime bounds checks on
/// [`Buffer::get`] or [`Buffer::get_mut`], whose index type carries the proof
/// that it lies below `N`.
#[repr(transparent)]
pub struct Buffer<N: Size::Value, T>
where
    Size::ToUSize<N>: USize::Value,
{
    ptr: NonNull<T>,
    _len: PhantomData<N>,
}

/// Borrowed, pointer-sized handle to exactly `N` elements of a [`Buffer`].
///
/// Shares the exact same `NonNull<T>` representation (8 bytes on 64-bit
/// targets) and implements `Copy` and `Clone` regardless of `T`. Unlike
/// [`Buffer`] the type itself carries no `Size::ToUSize` obligation, so it can
/// appear in the signature of the object-safe `BufferStorage::as_ref_storage`
/// method for a generic `N`; the element count is only needed by the methods
/// that read it.
#[repr(transparent)]
pub struct BufferRef<'a, N: Size::Value, T> {
    ptr: NonNull<T>,
    _marker: PhantomData<(&'a T, N)>,
}

unsafe impl<N: Size::Value, T: Send> Send for Buffer<N, T> where Size::ToUSize<N>: USize::Value {}
unsafe impl<N: Size::Value, T: Sync> Sync for Buffer<N, T> where Size::ToUSize<N>: USize::Value {}

unsafe impl<'a, N: Size::Value, T: Sync> Send for BufferRef<'a, N, T> {}
unsafe impl<'a, N: Size::Value, T: Sync> Sync for BufferRef<'a, N, T> {}

impl<'a, N: Size::Value, T> Copy for BufferRef<'a, N, T> {}

impl<'a, N: Size::Value, T> Clone for BufferRef<'a, N, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N: Size::Value, T> Drop for Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    fn drop(&mut self) {
        let _dealloc = DeallocGuard {
            ptr: self.ptr,
            len: len_of::<N>(),
        };
        unsafe {
            ptr::drop_in_place(ptr::slice_from_raw_parts_mut(
                self.ptr.as_ptr(),
                len_of::<N>(),
            ));
        }
    }
}

impl<N: Size::Value, T> Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    /// Allocates a buffer and initializes every slot `i` in `0..N` with `f(i)`.
    /// If `f` panics partway through, every already-initialized element is
    /// dropped and the allocation is freed.
    pub fn from_fn(mut f: impl FnMut(usize) -> T) -> Self {
        let len = len_of::<N>();
        let ptr = alloc_raw::<N, T>();
        let mut guard = InitGuard {
            ptr,
            len,
            initialized: 0,
        };
        for i in 0..len {
            let value = f(i);
            unsafe {
                ptr.as_ptr().add(i).write(value);
            }
            guard.initialized = i + 1;
        }
        mem::forget(guard);
        Self {
            ptr,
            _len: PhantomData,
        }
    }

    /// Allocates a buffer filled with `N` copies of `value`.
    pub fn filled(value: T) -> Self
    where
        T: Clone,
    {
        let len = len_of::<N>();
        let ptr = alloc_raw::<N, T>();
        let mut guard = InitGuard {
            ptr,
            len,
            initialized: 0,
        };
        for i in 0..(len - 1) {
            let cloned = value.clone();
            unsafe {
                ptr.as_ptr().add(i).write(cloned);
            }
            guard.initialized = i + 1;
        }
        unsafe {
            ptr.as_ptr().add(len - 1).write(value);
        }
        guard.initialized = len;
        mem::forget(guard);
        Self {
            ptr,
            _len: PhantomData,
        }
    }

    /// Validates `data.len() == N` once at the runtime boundary and moves the
    /// elements into a fixed-size [`Buffer`].
    pub fn from_vec(data: Vec<T>) -> Result<Self, String> {
        if data.len() != len_of::<N>() {
            return Err(format!(
                "buffer expects {} elements, but got {}",
                len_of::<N>(),
                data.len()
            ));
        }
        let mut iter = data.into_iter();
        Ok(Self::from_fn(|_| {
            iter.next().expect("validated vector length matches the dimension")
        }))
    }

    /// Validates `slice.len() == N` once at the runtime boundary and clones the
    /// elements into a fixed-size [`Buffer`].
    pub fn from_slice(slice: &[T]) -> Result<Self, String>
    where
        T: Clone,
    {
        if slice.len() != len_of::<N>() {
            return Err(format!(
                "buffer expects {} elements, but got {}",
                len_of::<N>(),
                slice.len()
            ));
        }
        Ok(Self::from_fn(|i| slice[i].clone()))
    }

    /// Zero-bounds-check element access.
    ///
    /// `I: DimIdx::Value<S = N>` is the whole proof: a `DimIdx` is `0 .. S`
    /// by construction of the `DimIdx` indexed family, and requiring `S = N`
    /// ties that bound to this buffer, so no runtime comparison can appear
    /// here. The lookup itself goes through [`Index<SafeIndex<N>>`], the one
    /// place in the crate that dereferences a raw pointer.
    ///
    /// # Compile-time bounds checking
    ///
    /// A `DimIdx` whose bound is the right *size class* but the wrong dimension
    /// is rejected by `rustc`'s trait solver:
    ///
    /// ```compile_fail
    /// use du_t3_example_tensor::buffer::Buffer;
    /// use du_t3_example_tensor::index::DimIdx;
    /// use du_t3_example_tensor::size::Size;
    ///
    /// let buf = Buffer::<Size::lit!(4), f32>::filled(1.0);
    /// let _ = buf.get::<DimIdx::lit!(0 below 5)>();
    /// ```
    ///
    /// The same holds one element past the end of the buffer:
    ///
    /// ```compile_fail
    /// use du_t3_example_tensor::buffer::Buffer;
    /// use du_t3_example_tensor::index::DimIdx;
    /// use du_t3_example_tensor::size::Size;
    ///
    /// let buf = Buffer::<Size::lit!(4), f32>::filled(1.0);
    /// let _ = buf.get::<DimIdx::lit!(4 below 5)>();
    /// ```
    #[inline]
    pub fn get<I>(&self) -> &T
    where
        I: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<N>>>,
        DimIdx::ToUSize<I>: USize::Value,
    {
        &self[SafeIndex::from_dim_idx::<I>()]
    }

    /// Zero-bounds-check mutable element access; see [`Buffer::get`].
    #[inline]
    pub fn get_mut<I>(&mut self) -> &mut T
    where
        I: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<N>>>,
        DimIdx::ToUSize<I>: USize::Value,
    {
        &mut self[SafeIndex::from_dim_idx::<I>()]
    }

    /// Borrows this buffer as a zero-copy [`BufferRef`].
    #[inline]
    pub fn as_ref(&self) -> BufferRef<'_, N, T> {
        BufferRef {
            ptr: self.ptr,
            _marker: PhantomData,
        }
    }

    /// Views the buffer as a shared slice of exactly `N` elements.
    #[inline]
    pub fn as_slice(&self) -> &[T] {
        unsafe { core::slice::from_raw_parts(self.ptr.as_ptr(), len_of::<N>()) }
    }

    /// Views the buffer as a mutable slice of exactly `N` elements.
    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        unsafe { core::slice::from_raw_parts_mut(self.ptr.as_ptr(), len_of::<N>()) }
    }

    /// Raw const pointer to element `0`.
    #[inline]
    pub fn as_ptr(&self) -> *const T {
        self.ptr.as_ptr()
    }

    /// Raw mutable pointer to element `0`.
    #[inline]
    pub fn as_mut_ptr(&mut self) -> *mut T {
        self.ptr.as_ptr()
    }

    /// Compile-time element count `N` (`>= 1`).
    #[inline]
    pub fn len(&self) -> usize {
        len_of::<N>()
    }

    /// Always `false`: `N: Size` is `One | Succ<S>`, so a [`Buffer`] is never
    /// empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        len_of::<N>() == 0
    }
}

impl<N: Size::Value, T> Index<SafeIndex<N>> for Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    type Output = T;

    /// The one unchecked pointer addition in the crate: `idx` was minted by a
    /// [`crate::span`] iterator (or by `SafeIndex::from_dim_idx`), so it is
    /// below `N` by construction.
    #[inline]
    fn index(&self, idx: SafeIndex<N>) -> &T {
        unsafe { &*self.ptr.as_ptr().add(idx.as_usize()) }
    }
}

impl<N: Size::Value, T> IndexMut<SafeIndex<N>> for Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    #[inline]
    fn index_mut(&mut self, idx: SafeIndex<N>) -> &mut T {
        unsafe { &mut *self.ptr.as_ptr().add(idx.as_usize()) }
    }
}

impl<N: Size::Value, T: Clone> Clone for Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    fn clone(&self) -> Self {
        let slice = self.as_slice();
        Self::from_fn(|i| slice[i].clone())
    }
}

impl<N: Size::Value, T: fmt::Debug> fmt::Debug for Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_slice().fmt(f)
    }
}

impl<N: Size::Value, T: PartialEq> PartialEq for Buffer<N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<'a, N: Size::Value, T> Index<SafeIndex<N>> for BufferRef<'a, N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    type Output = T;

    #[inline]
    fn index(&self, idx: SafeIndex<N>) -> &T {
        unsafe { &*self.ptr.as_ptr().add(idx.as_usize()) }
    }
}

impl<'a, N: Size::Value, T> BufferRef<'a, N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    /// Zero-bounds-check element access; see [`Buffer::get`].
    #[inline]
    pub fn get<I>(&self) -> &T
    where
        I: DimIdx::Value<__NF: DimIdx::Canonical<S: IsDefEq<N>>>,
        DimIdx::ToUSize<I>: USize::Value,
    {
        &self[SafeIndex::from_dim_idx::<I>()]
    }

    /// Views the borrowed storage as a shared slice of exactly `N` elements.
    #[inline]
    pub fn as_slice(&self) -> &'a [T] {
        unsafe { core::slice::from_raw_parts(self.ptr.as_ptr(), len_of::<N>()) }
    }

    /// Raw const pointer to element `0`.
    #[inline]
    pub fn as_ptr(&self) -> *const T {
        self.ptr.as_ptr()
    }

    /// Compile-time element count `N` (`>= 1`).
    #[inline]
    pub fn len(&self) -> usize {
        len_of::<N>()
    }

    /// Always `false`: `N: Size` is `One | Succ<S>`, so a [`BufferRef`] is
    /// never empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        len_of::<N>() == 0
    }
}

impl<'a, N: Size::Value, T: fmt::Debug> fmt::Debug for BufferRef<'a, N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_slice().fmt(f)
    }
}

impl<'a, N: Size::Value, T: PartialEq> PartialEq for BufferRef<'a, N, T>
where
    Size::ToUSize<N>: USize::Value,
{
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl<N: Size::Value> BufferStorage::Interface<N> for Buffer<N, f32>
where
    Size::ToUSize<N>: USize::Value,
{
    fn as_ptr(&self) -> *const f32 {
        Buffer::as_ptr(self)
    }

    fn as_slice(&self) -> &[f32] {
        Buffer::as_slice(self)
    }

    fn get_idx(&self, idx: SafeIndex<N>) -> &f32 {
        &self[idx]
    }

    fn as_ref_storage(&self) -> BufferRef<'_, N, f32> {
        self.as_ref()
    }
}

impl<'a, N: Size::Value> BufferStorage::Interface<N> for BufferRef<'a, N, f32>
where
    Size::ToUSize<N>: USize::Value,
{
    fn as_ptr(&self) -> *const f32 {
        BufferRef::as_ptr(self)
    }

    fn as_slice(&self) -> &[f32] {
        BufferRef::as_slice(self)
    }

    fn get_idx(&self, idx: SafeIndex<N>) -> &f32 {
        &self[idx]
    }

    fn as_ref_storage(&self) -> BufferRef<'_, N, f32> {
        *self
    }
}
