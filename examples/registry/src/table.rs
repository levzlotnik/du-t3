//! The statically typed table registry.

du_t3::setup!();

use crate::column::ColumnView;
use crate::lens::ColLens;
use crate::schema::{CellOf, ColSpec};
use crate::storage::{SchemaCols, SchemaOps, SchemaRow};
use du_t3::std::{TFin, TNat, TVec};

/// A table whose schema is the type-level vector `S`.
///
/// The runtime representation is the schema's [`SchemaCols`] structure: one
/// column buffer per column, in schema order, each with its own typed cell
/// vector. Two tables with different schemas therefore have different Rust
/// types and are never interchangeable.
pub struct TableRegistry<S: TVec::Value<ColSpec::AsType>>
where
    BuildSchemaOps<S>: SchemaOps::Expr<S>,
{
    cols: SchemaCols<S>,
}

du_t3::program! {
    use crate::lens::Focus is zfn;
    use crate::schema::{NullableCount, RowWidth} is zfn;
    use crate::storage::BuildSchemaOps is zfn;

    impl<S: TVec::Value<ColSpec::AsType>> TableRegistry<S>
    where
        BuildSchemaOps<S>: SchemaOps::Value<S>,
    {
        /// Creates an empty table for the schema `S`.
        pub fn new() -> Self {
            Self {
                cols: <BuildSchemaOps<S> as SchemaOps::Value<S>>::new_cols(),
            }
        }

        /// Appends one statically typed row.
        pub fn insert_row(&mut self, row: SchemaRow<S>) {
            <BuildSchemaOps<S> as SchemaOps::Value<S>>::push_row(&mut self.cols, row);
        }

        /// The number of rows stored in the table.
        pub fn row_count(&self) -> usize {
            <BuildSchemaOps<S> as SchemaOps::Value<S>>::row_count(&self.cols)
        }

        /// The number of columns declared by the schema.
        pub fn col_count(&self) -> usize
        where
            Eval<S::N>: TNat::Reify,
        {
            TNat::to_usize::<S::N>()
        }

        /// The fixed byte width of one row of the schema.
        pub fn row_byte_width(&self) -> usize
        where
            RowWidth<S>: TNat::Value,
            Eval<RowWidth<S>>: TNat::Reify,
        {
            TNat::to_usize::<RowWidth<S>>()
        }

        /// The number of nullable columns declared by the schema.
        pub fn nullable_count(&self) -> usize
        where
            NullableCount<S>: TNat::Value,
            Eval<NullableCount<S>>: TNat::Reify,
        {
            TNat::to_usize::<NullableCount<S>>()
        }

        /// The typed runtime column set of the table.
        pub fn columns(&self) -> &SchemaCols<S> {
            &self.cols
        }

        /// Borrows the statically typed cell slice `&[CellTy]` of column `Ix`.
        ///
        /// Computed through the compile-time [`Focus`] lens: out-of-bounds indices
        /// fail to compile, and the returned slice carries the exact Rust type of
        /// column `Ix` (`&[i64]`, `&[Option<f32>]`, `&[String]`, `&[bool]`, ...).
        ///
        /// ```
        /// use du_t3::std::TFin;
        /// use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};
        ///
        /// let mut table = TableRegistry::<FourColumnSchema>::new();
        /// table.insert_row(row![5_i64, None, String::from("ada"), true]);
        ///
        /// let ids: &[i64] = table.column::<TFin::lit!(0 below 4)>();
        /// let scores: &[Option<f32>] = table.column::<TFin::lit!(1 below 4)>();
        /// assert_eq!(ids, &[5]);
        /// assert_eq!(scores, &[None]);
        /// ```
        pub fn column<Ix: TFin::Value<N = S::N>>(
            &self,
        ) -> &[CellOf<ColLens::Spec<S, Eval<Focus<S, Ix>>>>]
        where
            Focus<S, Ix>: ColLens::Value<S, Columns = SchemaCols<S>>,
            ColLens::Spec<S, Eval<Focus<S, Ix>>>: ColSpec::Value,
        {
            <Eval<Focus<S, Ix>> as ColLens::Value<S>>::get(&self.cols)
                .as_inner()
                .as_slice()
        }

        /// Borrows the object-safe erased view of column `Ix`.
        ///
        /// Infallible: `Ix: TFin::Value<N = S::N>` and [`Focus`] guarantee at
        /// compile time that the column exists in `S`.
        pub fn column_view<Ix: TFin::Value<N = S::N>>(&self) -> &dyn ColumnView::AsDynTrait
        where
            Focus<S, Ix>: ColLens::Value<S, Columns = SchemaCols<S>>,
            ColLens::Spec<S, Eval<Focus<S, Ix>>>: ColSpec::Value,
        {
            <Eval<Focus<S, Ix>> as ColLens::Value<S>>::get(&self.cols)
        }

        /// The schema name of column `Ix`.
        pub fn column_name<Ix: TFin::Value<N = S::N>>(&self) -> &'static str
        where
            Focus<S, Ix>: ColLens::Value<S, Columns = SchemaCols<S>>,
            ColLens::Spec<S, Eval<Focus<S, Ix>>>: ColSpec::Value,
        {
            self.column_view::<Ix>().col_name()
        }

        /// Visits every column view in schema order.
        pub fn visit_columns<F: FnMut(&dyn ColumnView::AsDynTrait)>(&self, mut f: F) {
            <BuildSchemaOps<S> as SchemaOps::Value<S>>::visit_views(&self.cols, &mut f);
        }

        /// Describes every column through heterogeneous dispatch.
        pub fn describe_schema(&self) -> Vec<String> {
            let mut out = Vec::new();
            self.visit_columns(|column| out.push(column.summary()));
            out
        }

        /// Formats every stored cell, one vector of cells per column.
        pub fn cells(&self) -> Vec<Vec<String>> {
            let rows = self.row_count();
            let mut out = Vec::new();
            self.visit_columns(|column| {
                let mut cells = Vec::new();
                for row in 0..rows {
                    match column.format_cell(row) {
                        Some(text) => cells.push(text),
                        None => cells.push(String::new()),
                    }
                }
                out.push(cells);
            });
            out
        }
    }

    impl<S: TVec::Value<ColSpec::AsType>> Default for TableRegistry<S>
    where
        BuildSchemaOps<S>: SchemaOps::Value<S>,
    {
        fn default() -> Self {
            Self::new()
        }
    }
}
