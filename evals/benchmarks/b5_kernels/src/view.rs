//! Runtime containers parameterized by evaluated `::Value` types (`NbE -> Mono`).

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::TNat;

use crate::dim::{Dim, USize};
use crate::layout::{GridLayout, RuntimeDims, TransposeLayout};

/// Fixed-length 1D signal whose element count `N` is an evaluated `Dim::Value`.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal<N: Dim::Value> {
    data: Vec<f32>,
    _marker: PhantomData<fn() -> N>,
}

/// Borrowed window `[Start .. Start + Len)` into a [`Signal<Cap>`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window<'a, Start: TNat::Value, Len: Dim::Value, Cap: Dim::Value> {
    slice: &'a [f32],
    _marker: PhantomData<fn() -> (Start, Len, Cap)>,
}

/// Row-major 2D grid whose layout `L` is an evaluated `GridLayout::Value`.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid<L: GridLayout::Value> {
    data: Vec<f32>,
    _marker: PhantomData<fn() -> L>,
}

/// Quoting type alias normalizing `TransposeLayout<L>` at the runtime boundary.
pub type TransposedGrid<L> = Grid<Eval<TransposeLayout<L>>>;

du_t3::program! {
    extern crate::dim::Dim::ToUSize is zfn;
    use crate::layout::LayoutDims is zfn;

    impl<N: Dim::Value> Signal<N> {
        /// Build a signal from a `Vec<f32>` whose length matches `N`.
        pub fn from_vec(data: Vec<f32>) -> Self
        where
            Dim::ToUSize<N>: USize::Value,
        {
            assert_eq!(data.len(), <Dim::ToUSize<N> as USize::Value>::VALUE);
            Self {
                data,
                _marker: PhantomData,
            }
        }

        /// Borrow the backing slice.
        pub fn as_slice(&self) -> &[f32] {
            &self.data
        }
    }

    impl<'a, Start: TNat::Value, Len: Dim::Value, Cap: Dim::Value> Window<'a, Start, Len, Cap> {
        /// Construct a verified window slice (internal helper for `slice_window`).
        pub(crate) fn new_checked(slice: &'a [f32]) -> Self {
            Self {
                slice,
                _marker: PhantomData,
            }
        }

        /// Borrow the window slice.
        pub fn as_slice(&self) -> &[f32] {
            self.slice
        }
    }

    impl<L: GridLayout::Value> Grid<L> {
        /// Build a 2D grid from row-major data whose length matches `L`'s `Len`.
        pub fn from_vec(data: Vec<f32>) -> Self
        where
            LayoutDims<L>: RuntimeDims::Value,
        {
            assert_eq!(data.len(), <LayoutDims<L> as RuntimeDims::Value>::LEN);
            Self {
                data,
                _marker: PhantomData,
            }
        }

        /// Borrow the row-major backing slice.
        pub fn as_slice(&self) -> &[f32] {
            &self.data
        }

        /// Consume the grid into its backing `Vec<f32>`.
        pub fn into_vec(self) -> Vec<f32> {
            self.data
        }
    }
}
