//! Typed columnar mini-query engine.
//!
//! Schemas are type-level vectors of [`ColSpec`] witnesses. Runtime columns
//! store real `Vec<i64>`, `Vec<f64>`, `Vec<String>`, and `Vec<bool>` buffers,
//! while `select`, `project`, `filter`, and `concat_schemas` preserve the
//! schema invariants.

pub mod column;
pub mod schema;
pub mod table;

pub use column::{Column, ColumnData, ColumnView, RuntimeKind, TypedColumn};
pub use schema::{
    ActiveCol, ColIndex, ColKind, ColSpec, IdCol, NameCol, ScoreCol, Schema3, Schema4,
    Select, Three, Two, Ix0Of3, Ix1Of3, Ix2Of3,
};
pub use table::{RowView, Table, concat_schemas};