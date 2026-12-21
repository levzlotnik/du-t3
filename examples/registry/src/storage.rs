//! Indexed runtime storage: rows, columns, and their schema-driven builders.
//!
//! [`Row`] and [`Columns`] are stateful, `TVec`-indexed `zenum`s: the index of
//! each value is exactly the schema it belongs to. [`SchemaOps`] is the
//! type-level interface that builds storage for one schema and pushes rows
//! into it, while [`BuildSchemaOps`] discharges it structurally with one
//! inline witness for the empty schema and one [`ConsSchemaOps`] witness per
//! column.
//!
//! The `row!` macro keeps row construction terse:
//! `row![1_i64, None, String::from("ada"), true]`.

use crate::column::{ColumnBuf, ColumnView};
use crate::schema::{CellOf, ColSpec};
use du_t3::std::{TNat, TVec};

du_t3::setup!();

du_t3::program! {
    /// A runtime row whose index is the schema it belongs to.
    zenum Row: <S: TVec::Value<ColSpec::AsType>> -> Type {
        /// The empty row of the empty schema.
        Empty => Row::Value<S = TVec::VNil<ColSpec::AsType>>,
        /// A head cell followed by the rest of the row.
        Cons<
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType>,
            Cell: Sized,
            Rest: Row::Value<S = Tail>,
        > {
            /// The head cell, typed by the head column's cell type.
            value: Cell,
            /// The rest of the row.
            rest: Rest,
        } => Row::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }

    /// The runtime columns of a table whose index is its schema.
    zenum Columns: <S: TVec::Value<ColSpec::AsType>> -> Type {
        /// The empty column set of the empty schema.
        Empty => Columns::Value<S = TVec::VNil<ColSpec::AsType>>,
        /// A head column followed by the rest of the columns.
        Cons<
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType>,
            Buf: ColumnView::Interface,
            Rest: Columns::Value<S = Tail>,
        > {
            /// The head column buffer.
            col: ColumnView::Data<Buf>,
            /// The rest of the columns.
            rest: Rest,
        } => Columns::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }

    /// Per-schema storage operations.
    zstruct SchemaOps<S: TVec::Value<ColSpec::AsType>> {
        /// The runtime columns of the schema.
        type Cols: Columns::Value<S = S>;
        /// The runtime row type accepted by [`Self::push_row`].
        type Row: crate::storage::Row::Value<S = S>;
        /// Builds empty columns for the schema.
        fn new_cols() -> Self::Cols;
        /// Appends one row to the columns.
        fn push_row(cols: &mut Self::Cols, row: Self::Row);
        /// The number of rows stored in the columns.
        fn row_count(cols: &Self::Cols) -> usize;
        /// Visits every column view in schema order.
        fn visit_views<F: FnMut(&dyn ColumnView::AsDynTrait)>(cols: &Self::Cols, f: &mut F);
    }

    /// Builds the storage operations of the schema `S`.
    zfn BuildSchemaOps<S: TVec::Value<ColSpec::AsType>>: SchemaOps::Value<S> {
        match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> {
            TVec::VNil<ColSpec::AsType> => SchemaOps::Value<TVec::VNil<ColSpec::AsType>> {
                type Cols = Columns::Empty;
                type Row = Row::Empty;
                fn new_cols() -> Columns::Empty {
                    Columns::Empty
                }
                fn push_row(_cols: &mut Columns::Empty, _row: Row::Empty) {}
                fn row_count(_cols: &Columns::Empty) -> usize {
                    0
                }
                fn visit_views<F: FnMut(&dyn ColumnView::AsDynTrait)>(
                    _cols: &Columns::Empty,
                    _f: &mut F,
                ) {
                }
            },
            TVec::VCons<ColSpec::AsType, Head: ColSpec::Value, Tail: TVec::Value<ColSpec::AsType>> =>
                SchemaOps::Data<
                    TVec::VCons<ColSpec::AsType, Head, Tail>,
                    ConsSchemaOps<Head, Tail, BuildSchemaOps<Tail>>,
                >,
        }
    }
}

/// Storage operations for a non-empty schema: one column plus the tail's
/// operations.
pub struct ConsSchemaOps<Head, Tail, TailOps>(
    core::marker::PhantomData<(Head, Tail, TailOps)>,
);

impl<Head, Tail, TailOps> SchemaOps::Interface<TVec::VCons<ColSpec::AsType, Head, Tail>>
    for ConsSchemaOps<Head, Tail, TailOps>
where
    Head: ColSpec::Value,
    Tail: TVec::Value<ColSpec::AsType>,
    TailOps: SchemaOps::Value<Tail>,
{
    type Cols = Columns::Cons<
        Head,
        Tail,
        ColumnBuf<Head>,
        <TailOps as SchemaOps::Value<Tail>>::Cols,
    >;
    type Row = crate::storage::Row::Cons<
        Head,
        Tail,
        CellOf<Head>,
        <TailOps as SchemaOps::Value<Tail>>::Row,
    >;

    fn new_cols() -> Self::Cols {
        Columns::Cons::new(
            ColumnView::Data::new(ColumnBuf::<Head>::new()),
            <TailOps as SchemaOps::Value<Tail>>::new_cols(),
        )
    }

    fn push_row(cols: &mut Self::Cols, row: Self::Row) {
        cols.col.push(row.value);
        <TailOps as SchemaOps::Value<Tail>>::push_row(&mut cols.rest, row.rest);
    }

    fn row_count(cols: &Self::Cols) -> usize {
        cols.col.len()
    }

    fn visit_views<F: FnMut(&dyn ColumnView::AsDynTrait)>(cols: &Self::Cols, f: &mut F) {
        f(&cols.col);
        <TailOps as SchemaOps::Value<Tail>>::visit_views(&cols.rest, f);
    }
}

/// The runtime column type of the schema `S`.
pub type SchemaCols<S> = <BuildSchemaOps<S> as SchemaOps::Value<S>>::Cols;

/// The runtime row type of the schema `S`.
pub type SchemaRow<S> = <BuildSchemaOps<S> as SchemaOps::Value<S>>::Row;

/// Builds a statically typed [`Row`] value.
///
/// `row![a, b, c]` expands to
/// `Row::Cons::new(a, Row::Cons::new(b, Row::Cons::new(c, Row::Empty)))`, and
/// `row![]` expands to `Row::Empty`.
#[macro_export]
macro_rules! row {
    () => {
        $crate::storage::Row::Empty
    };
    ($head:expr $(, $tail:expr)* $(,)?) => {
        $crate::storage::Row::Cons::new($head, $crate::row![$($tail),*])
    };
}
