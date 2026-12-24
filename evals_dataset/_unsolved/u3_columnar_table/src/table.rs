//! Typed table storage, row selection, projection, filtering, and concatenation.

use core::marker::PhantomData;

use crate::column::{Column, ColumnView, TypedColumn};
use crate::schema::{ColIndex, ColKind, ColSpec};
use du_t3::std::{TFin, TNat, TVec};

du_t3::setup!();

/// A table whose schema is the type-level vector `S`.
pub struct Table<S: TVec::Value<ColSpec::AsType>> {
    columns: Vec<ColumnView::Data<Column>>,
    _marker: PhantomData<fn() -> S>,
}

impl<S: TVec::Value<ColSpec::AsType>> Clone for Table<S> {
    fn clone(&self) -> Self {
        Self {
            columns: self.columns.clone(),
            _marker: PhantomData,
        }
    }
}

/// A borrowed row view used by [`Table::filter`].
pub struct RowView<'a> {
    columns: &'a [ColumnView::Data<Column>],
    row: usize,
}

impl<'a> RowView<'a> {
    /// Number of columns in the row.
    pub fn len(&self) -> usize {
        self.columns.len()
    }

    /// Whether the row has no columns.
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// Format the cell at `column`, or `None` when out of bounds.
    pub fn cell_text(&self, column: usize) -> Option<String> {
        let view: &dyn ColumnView::AsDynTrait = self.columns.get(column)?;
        view.format_cell(self.row)
    }
}

du_t3::program! {
    use zfn TVec::{Append as _, Index as _};
    use zfn crate::schema::Select;

    impl<S: TVec::Value<ColSpec::AsType>> Table<S> {
        /// Build a table from runtime columns, checking the column count.
        pub fn from_columns(columns: Vec<Column>) -> Self
        where
            Eval<S::N>: TNat::Reify,
        {
            todo!("check the runtime column count against `S::N` and build the table")
        }

        /// Build an empty table with the schema's column count.
        pub fn empty() -> Self
        where
            Eval<S::N>: TNat::Reify,
        {
            Self {
                columns: Vec::new(),
                _marker: PhantomData,
            }
        }

        /// Number of rows.
        pub fn row_count(&self) -> usize {
            todo!("return the row count of the first column")
        }

        /// Number of columns.
        pub fn col_count(&self) -> usize {
            todo!("return the number of columns")
        }

        /// Borrow the runtime columns.
        pub fn columns(&self) -> &[ColumnView::Data<Column>] {
            &self.columns
        }

        /// Borrow a column at a compile-time-bounded index.
        ///
        /// An index outside the schema must fail to compile; author a
        /// `compile_fail` doctest for it.
        pub fn column<Ix: TFin::Value<N = S::N>>(&self) -> &Column
        where
            Eval<Ix>: TFin::Reify,
        {
            todo!("project the bounded index to `usize` and borrow the column")
        }

        /// Borrow a column as an object-safe view.
        pub fn column_view<Ix: TFin::Value<N = S::N>>(&self) -> &dyn ColumnView::AsDynTrait
        where
            Eval<Ix>: TFin::Reify,
        {
            &self.columns[TFin::to_usize::<Ix>()]
        }

        /// Borrow a column with a statically checked kind.
        ///
        /// Requesting the wrong Rust cell type must fail to compile; author a
        /// `compile_fail` doctest for it.
        pub fn column_typed<Ix: TFin::Value<N = S::N>, K: ColKind::Value>(
            &self,
        ) -> TypedColumn<'_, K>
        where
            TVec::Index<ColSpec::AsType, S, Ix>: ColSpec::Value,
            ColSpec::Kind<TVec::Index<ColSpec::AsType, S, Ix>> := K,
            Eval<Ix>: TFin::Reify,
        {
            todo!("check the column kind and return a typed column reference")
        }

        /// Select rows by runtime indices, preserving the schema.
        pub fn select(&self, rows: &[usize]) -> Table<S> {
            todo!("validate row indices and gather the selected rows")
        }

        /// Keep rows satisfying `predicate`.
        pub fn filter<F: Fn(&RowView<'_>) -> bool>(&self, predicate: F) -> Table<S> {
            todo!("evaluate the predicate for each row and keep matching rows")
        }

        /// Project onto a type-level vector of bounded column indices.
        pub fn project<
            Len: TNat::Value,
            Indices: TVec::Value<ColIndex::AsType<Len>>,
            Out: TVec::Value<ColSpec::AsType>,
        >(
            &self,
            indices: &[usize],
        ) -> Table<Out>
        where
            S: TVec::Value<ColSpec::AsType, N = Len>,
            Eval<Select<Len, S, Indices>> = Out,
            Eval<Indices::N>: TNat::Reify,
        {
            todo!("validate the runtime indices and project the selected columns")
        }

        /// Format one row through `&dyn ColumnView::AsDynTrait`.
        pub fn format_row(&self, row: usize) -> Vec<String> {
            todo!("format every column through `ColumnView::AsDynTrait`")
        }

        /// Describe every column through heterogeneous dispatch.
        pub fn describe_schema(&self) -> Vec<String> {
            todo!("describe every column through `ColumnView::AsDynTrait`")
        }

        /// Build a borrowed row view.
        pub fn row_view(&self, row: usize) -> RowView<'_> {
            RowView {
                columns: &self.columns,
                row,
            }
        }
    }

    /// Concatenate two tables with schemas `A` and `B`.
    pub fn concat_schemas<
        A: TVec::Value<ColSpec::AsType>,
        B: TVec::Value<ColSpec::AsType>,
        Out: TVec::Value<ColSpec::AsType>,
    >(
        left: &Table<A>,
        right: &Table<B>,
    ) -> Table<Out>
    where
        Eval<TVec::Append<ColSpec::AsType, A, B>> = Out,
    {
        todo!("concatenate the runtime columns of both tables")
    }
}