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
            assert_eq!(columns.len(), TNat::to_usize::<S::N>());
            Self {
                columns: columns.into_iter().map(ColumnView::Data::new).collect(),
                _marker: PhantomData,
            }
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
            self.columns.first().map_or(0, |column| column.as_inner().len())
        }

        /// Number of columns.
        pub fn col_count(&self) -> usize {
            self.columns.len()
        }

        /// Borrow the runtime columns.
        pub fn columns(&self) -> &[ColumnView::Data<Column>] {
            &self.columns
        }

        /// Borrow a column at a compile-time-bounded index.
        ///
        /// An index outside the schema fails to compile:
        /// ```compile_fail
        /// use du_t3::std::TFin;
        /// use du_t3_ds_u3_columnar_table::{Column, Schema3, Table};
        /// let table = Table::<Schema3>::from_columns(vec![
        ///     Column::int("id", vec![1]),
        ///     Column::float("score", vec![1.5]),
        ///     Column::text("name", vec![String::from("a")]),
        /// ]);
        /// let _ = table.column::<TFin::lit!(0 below 4)>();
        /// ```
        pub fn column<Ix: TFin::Value<N = S::N>>(&self) -> &Column
        where
            Eval<Ix>: TFin::Reify,
        {
            &self.columns[TFin::to_usize::<Ix>()].as_inner()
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
        /// Requesting the wrong Rust cell type fails to compile:
        /// ```compile_fail
        /// use du_t3::std::TFin;
        /// use du_t3_ds_u3_columnar_table::{ColKind, Column, Schema3, Table};
        /// let table = Table::<Schema3>::from_columns(vec![
        ///     Column::int("id", vec![1]),
        ///     Column::float("score", vec![1.5]),
        ///     Column::text("name", vec![String::from("a")]),
        /// ]);
        /// let _ = table
        ///     .column_typed::<TFin::lit!(1 below 3), ColKind::Int>()
        ///     .as_slice();
        /// ```
        pub fn column_typed<Ix: TFin::Value<N = S::N>, K: ColKind::Value>(
            &self,
        ) -> TypedColumn<'_, K>
        where
            TVec::Index<ColSpec::AsType, S, Ix>: ColSpec::Value,
            ColSpec::Kind<TVec::Index<ColSpec::AsType, S, Ix>> := K,
            Eval<Ix>: TFin::Reify,
        {
            TypedColumn::new(self.column::<Ix>())
        }

        /// Select rows by runtime indices, preserving the schema.
        pub fn select(&self, rows: &[usize]) -> Table<S> {
            let row_count = self.row_count();
            assert!(rows.iter().all(|&row| row < row_count));
            Table {
                columns: self
                    .columns
                    .iter()
                    .map(|column| ColumnView::Data::new(column.as_inner().take_rows(rows)))
                    .collect(),
                _marker: PhantomData,
            }
        }

        /// Keep rows satisfying `predicate`.
        pub fn filter<F: Fn(&RowView<'_>) -> bool>(&self, predicate: F) -> Table<S> {
            let mut keep = Vec::new();
            for row in 0..self.row_count() {
                let view = RowView {
                    columns: &self.columns,
                    row,
                };
                if predicate(&view) {
                    keep.push(row);
                }
            }
            self.select(&keep)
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
            assert_eq!(indices.len(), TNat::to_usize::<Indices::N>());
            assert!(indices.iter().all(|&index| index < self.columns.len()));
            Table {
                columns: indices
                    .iter()
                    .map(|&index| self.columns[index].clone())
                    .collect(),
                _marker: PhantomData,
            }
        }

        /// Format one row through `&dyn ColumnView::AsDynTrait`.
        pub fn format_row(&self, row: usize) -> Vec<String> {
            self.columns
                .iter()
                .map(|column| {
                    let view: &dyn ColumnView::AsDynTrait = column;
                    view.format_cell(row).unwrap_or_default()
                })
                .collect()
        }

        /// Describe every column through heterogeneous dispatch.
        pub fn describe_schema(&self) -> Vec<String> {
            self.columns
                .iter()
                .map(|column| {
                    let view: &dyn ColumnView::AsDynTrait = column;
                    view.summary()
                })
                .collect()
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
        let mut columns = left.columns.clone();
        columns.extend(right.columns.clone());
        Table {
            columns,
            _marker: PhantomData,
        }
    }
}