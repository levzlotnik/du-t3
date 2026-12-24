//! Runtime column buffers and object-safe column views.

use core::marker::PhantomData;

use crate::schema::ColKind;

du_t3::setup!();

du_t3::program! {
    /// An object-safe view of one runtime column.
    zstruct ColumnView {
        fn col_name(&self) -> &'static str;
        fn kind_tag(&self) -> &'static str;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;
        fn summary(&self) -> String {
            format!(
                "{}:{} (rows={})",
                self.col_name(),
                self.kind_tag(),
                self.row_count(),
            )
        }
    }
}

/// Runtime mirror of [`ColKind`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeKind {
    /// Signed 64-bit integers.
    Int,
    /// 64-bit floats.
    Float,
    /// UTF-8 strings.
    Text,
    /// Booleans.
    Flag,
}

impl RuntimeKind {
    /// Stable diagnostic tag.
    pub fn tag(self) -> &'static str {
        match self {
            RuntimeKind::Int => "int",
            RuntimeKind::Float => "float",
            RuntimeKind::Text => "text",
            RuntimeKind::Flag => "flag",
        }
    }
}

/// Homogeneous runtime column storage.
#[derive(Clone, Debug, PartialEq)]
pub enum ColumnData {
    /// `Vec<i64>` storage.
    Int(Vec<i64>),
    /// `Vec<f64>` storage.
    Float(Vec<f64>),
    /// `Vec<String>` storage.
    Text(Vec<String>),
    /// `Vec<bool>` storage.
    Flag(Vec<bool>),
}

/// A named runtime column.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    name: &'static str,
    kind: RuntimeKind,
    data: ColumnData,
}

impl Column {
    /// Build an integer column.
    pub fn int(name: &'static str, data: Vec<i64>) -> Self {
        Self {
            name,
            kind: RuntimeKind::Int,
            data: ColumnData::Int(data),
        }
    }

    /// Build a float column.
    pub fn float(name: &'static str, data: Vec<f64>) -> Self {
        Self {
            name,
            kind: RuntimeKind::Float,
            data: ColumnData::Float(data),
        }
    }

    /// Build a text column.
    pub fn text(name: &'static str, data: Vec<String>) -> Self {
        Self {
            name,
            kind: RuntimeKind::Text,
            data: ColumnData::Text(data),
        }
    }

    /// Build a boolean column.
    pub fn flag(name: &'static str, data: Vec<bool>) -> Self {
        Self {
            name,
            kind: RuntimeKind::Flag,
            data: ColumnData::Flag(data),
        }
    }

    /// The runtime kind.
    pub fn kind(&self) -> RuntimeKind {
        self.kind
    }

    /// The column name.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// Number of stored rows.
    pub fn len(&self) -> usize {
        match &self.data {
            ColumnData::Int(v) => v.len(),
            ColumnData::Float(v) => v.len(),
            ColumnData::Text(v) => v.len(),
            ColumnData::Flag(v) => v.len(),
        }
    }

    /// Whether the column has no rows.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Borrow the integer cells, if this is an integer column.
    pub fn as_int(&self) -> Option<&[i64]> {
        match &self.data {
            ColumnData::Int(v) => Some(v),
            _ => None,
        }
    }

    /// Borrow the float cells, if this is a float column.
    pub fn as_float(&self) -> Option<&[f64]> {
        match &self.data {
            ColumnData::Float(v) => Some(v),
            _ => None,
        }
    }

    /// Borrow the text cells, if this is a text column.
    pub fn as_text(&self) -> Option<&[String]> {
        match &self.data {
            ColumnData::Text(v) => Some(v),
            _ => None,
        }
    }

    /// Borrow the boolean cells, if this is a flag column.
    pub fn as_flag(&self) -> Option<&[bool]> {
        match &self.data {
            ColumnData::Flag(v) => Some(v),
            _ => None,
        }
    }

    /// Format one cell.
    pub fn format_cell(&self, row: usize) -> Option<String> {
        match &self.data {
            ColumnData::Int(v) => v.get(row).map(|cell| cell.to_string()),
            ColumnData::Float(v) => v.get(row).map(|cell| cell.to_string()),
            ColumnData::Text(v) => v.get(row).cloned(),
            ColumnData::Flag(v) => v.get(row).map(|cell| cell.to_string()),
        }
    }

    /// Keep only `rows`, preserving their order.
    pub fn take_rows(&self, rows: &[usize]) -> Self {
        let data = match &self.data {
            ColumnData::Int(v) => ColumnData::Int(rows.iter().map(|&row| v[row]).collect()),
            ColumnData::Float(v) => ColumnData::Float(rows.iter().map(|&row| v[row]).collect()),
            ColumnData::Text(v) => {
                ColumnData::Text(rows.iter().map(|&row| v[row].clone()).collect())
            }
            ColumnData::Flag(v) => ColumnData::Flag(rows.iter().map(|&row| v[row]).collect()),
        };
        Self {
            name: self.name,
            kind: self.kind,
            data,
        }
    }
}

impl ColumnView::Interface for Column {
    fn col_name(&self) -> &'static str {
        self.name
    }

    fn kind_tag(&self) -> &'static str {
        self.kind.tag()
    }

    fn row_count(&self) -> usize {
        self.len()
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.format_cell(row)
    }
}

impl Clone for ColumnView::Data<Column> {
    fn clone(&self) -> Self {
        ColumnView::Data::new(self.as_inner().clone())
    }
}

/// A column reference whose type-level kind is `K`.
pub struct TypedColumn<'a, K: ColKind::Value> {
    column: &'a Column,
    _marker: PhantomData<fn() -> K>,
}

impl<'a, K: ColKind::Value> TypedColumn<'a, K> {
    /// Wrap a column with a type-level kind witness.
    pub fn new(column: &'a Column) -> Self {
        Self {
            column,
            _marker: PhantomData,
        }
    }

    /// The underlying column.
    pub fn column(&self) -> &'a Column {
        self.column
    }
}

impl<'a> TypedColumn<'a, ColKind::Int> {
    /// Borrow the integer cells.
    pub fn as_slice(&self) -> &[i64] {
        self.column.as_int().expect("integer column")
    }
}

impl<'a> TypedColumn<'a, ColKind::Float> {
    /// Borrow the float cells.
    pub fn as_slice(&self) -> &[f64] {
        self.column.as_float().expect("float column")
    }
}

impl<'a> TypedColumn<'a, ColKind::Text> {
    /// Borrow the text cells.
    pub fn as_slice(&self) -> &[String] {
        self.column.as_text().expect("text column")
    }
}

impl<'a> TypedColumn<'a, ColKind::Flag> {
    /// Borrow the boolean cells.
    pub fn as_slice(&self) -> &[bool] {
        self.column.as_flag().expect("flag column")
    }
}

/// A convenience alias for the runtime column type.
pub type ColumnAlias = Column;