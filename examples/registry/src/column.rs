//! Erased column views and the single homogeneous column buffer.
//!
//! [`ColumnView`] is the object-safe face of a column: its schema name, its
//! kind tag, its nullability, its row count, and the formatted cells. Because
//! `du_t3::program!` derives `ColumnView::AsDynTrait` with a blanket
//! implementation, any [`ColumnBuf`] can be visited through
//! `&dyn ColumnView::AsDynTrait` while table code keeps the concrete
//! `ColumnBuf<C>` type.
//!
//! [`ColumnBuf`] is generic over a [`ColSpec`] point,
//! so one buffer type serves every column kind and every nullability: the
//! element type `CellOf<C>` already carries both decisions.

use crate::kind::ColRepr;
use crate::schema::{CellOf, ColSpec};

du_t3::setup!();

du_t3::program! {
    /// An erased view of one runtime column.
    zstruct ColumnView {
        /// The column's schema name.
        fn col_name(&self) -> &'static str;
        /// The column kind's stable diagnostic tag.
        fn kind_tag(&self) -> &'static str;
        /// Whether the column accepts absent cells.
        fn is_nullable(&self) -> bool;
        /// The number of rows currently stored.
        fn row_count(&self) -> usize;
        /// Formats one stored row, or `None` when the row is out of bounds.
        fn format_cell(&self, row: usize) -> Option<String>;
        /// A one-line description of the column, inherited by every witness.
        fn summary(&self) -> String {
            format!(
                "{}:{} (nullable={}, rows={})",
                self.col_name(),
                self.kind_tag(),
                self.is_nullable(),
                self.row_count(),
            )
        }
    }
}

/// A homogeneous column buffer for the column spec `C`.
pub struct ColumnBuf<C: ColSpec::AsTrait> {
    cells: Vec<CellOf<C>>,
}

impl<C: ColSpec::AsTrait> ColumnBuf<C> {
    /// Creates an empty column buffer.
    pub fn new() -> Self {
        Self { cells: Vec::new() }
    }

    /// Appends one cell.
    pub fn push(&mut self, cell: CellOf<C>) {
        self.cells.push(cell);
    }

    /// The number of stored cells.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether the buffer holds no cells.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The stored cells as a statically typed slice.
    pub fn as_slice(&self) -> &[CellOf<C>] {
        &self.cells
    }

    /// The cell at `row`, or `None` when `row` is out of bounds.
    pub fn get(&self, row: usize) -> Option<&CellOf<C>> {
        self.cells.get(row)
    }
}

impl<C: ColSpec::AsTrait> Default for ColumnBuf<C> {
    fn default() -> Self {
        Self::new()
    }
}

impl<C: ColSpec::AsTrait> ColumnView::Interface for ColumnBuf<C> {
    fn col_name(&self) -> &'static str {
        <C as ColSpec::AsTrait>::NAME
    }

    fn kind_tag(&self) -> &'static str {
        <ColSpec::Repr<C> as ColRepr::AsTrait>::KIND_TAG
    }

    fn is_nullable(&self) -> bool {
        <ColSpec::Repr<C> as ColRepr::AsTrait>::IS_NULLABLE
    }

    fn row_count(&self) -> usize {
        self.len()
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.get(row)
            .map(|cell| <ColSpec::Repr<C> as ColRepr::AsTrait>::format_value(cell))
    }
}
