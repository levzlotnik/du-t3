//! Statically typed columnar storage, where `du_t3::program!` computes each
//! table's schema measures and column types while the runtime columns stay
//! ordinary Rust buffers.
//!
//! A schema is a `TVec` of [`ColSpec`] points, so the number of columns, their
//! order, their byte widths, and their nullability are all visible to the type
//! system:
//!
//! * [`ColKind`] classifies a column as `Int`, `Float`, `Text`, or `Flag`;
//!   `ColKind::ByteWidth` assigns each kind a fixed width and
//!   `ColKind::EqKind` compares two kinds.
//! * [`ColRepr`] is the resolved representation of one column: its kind, its
//!   nullability, its Rust cell type, and the formatter for a cell.
//!   `ColKind::Repr` computes it in one place, so a nullable `Float` and a
//!   non-nullable `Float` share every downstream buffer, row, and lens.
//! * [`RowWidth`] sums the fixed byte widths of a schema and
//!   [`NullableCount`] counts its nullable columns, both by recursion over the
//!   type-level vector.
//! * [`Row`] and [`Columns`] are stateful, schema-indexed `zenum`s: a row
//!   value's index is exactly the schema it belongs to, and so is the runtime
//!   column set.
//! * [`TableRegistry`] pairs a schema with its [`Columns`]. The [`row!`] macro
//!   builds rows whose length, cell types, and nullability are enforced
//!   statically, and a column index is bounded by the schema length, so an
//!   out-of-bounds access never compiles.
//!
//! # Quickstart
//!
//! ```
//! use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<FourColumnSchema>::new();
//! assert_eq!(table.col_count(), 4);
//! assert_eq!(table.row_byte_width(), 29);
//! assert_eq!(table.nullable_count(), 1);
//!
//! table.insert_row(row![1_i64, None, String::from("ada"), true]);
//! table.insert_row(row![2_i64, Some(9.5_f32), String::from("grace"), false]);
//!
//! assert_eq!(table.row_count(), 2);
//! assert_eq!(
//!     table.describe_schema(),
//!     vec![
//!         String::from("id:Int (nullable=false, rows=2)"),
//!         String::from("score:Float (nullable=true, rows=2)"),
//!         String::from("name:Text (nullable=false, rows=2)"),
//!         String::from("active:Flag (nullable=false, rows=2)"),
//!     ]
//! );
//! assert_eq!(
//!     table.cells(),
//!     vec![
//!         vec![String::from("1"), String::from("2")],
//!         vec![String::from("NULL"), String::from("9.5")],
//!         vec![String::from("ada"), String::from("grace")],
//!         vec![String::from("true"), String::from("false")],
//!     ]
//! );
//! ```
//!
//! Column access stays statically typed as well: [`TableRegistry::column`]
//! projects any bounded [`TFin`](du_t3::std::TFin) index through the
//! compile-time [`Focus`] lens into a typed Rust slice:
//!
//! ```
//! use du_t3::std::TFin;
//! use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<FourColumnSchema>::new();
//! table.insert_row(row![5_i64, None, String::from("ada"), true]);
//!
//! let ids: &[i64] = table.column::<TFin::lit!(0 below 4)>();
//! let scores: &[Option<f32>] = table.column::<TFin::lit!(1 below 4)>();
//! assert_eq!(ids, &[5]);
//! assert_eq!(scores, &[None]);
//! ```
//!
//! The column set is also heterogeneous: [`TableRegistry::visit_columns`]
//! dispatches through the auto-emitted `ColumnView::AsDynTrait`, and
//! [`TableRegistry::column_view`] reaches one column by a bounded index without
//! any runtime `Option` fallback.
//!
//! ```
//! use du_t3::std::TFin;
//! use du_t3_example_registry::{row, ThreeColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<ThreeColumnSchema>::new();
//! table.insert_row(row![7_i64, None, String::from("lin")]);
//!
//! let score = table.column_view::<TFin::lit!(1 below 3)>();
//! assert_eq!(score.format_cell(0), Some(String::from("NULL")));
//! assert_eq!(table.column_name::<TFin::lit!(2 below 3)>(), "name");
//! ```
//!
//! # Compile-time schema checking
//!
//! A column index is bounded by the schema length, so a three-column table has
//! no fourth column:
//!
//! ```compile_fail
//! use du_t3::std::TFin;
//! use du_t3_example_registry::{TableRegistry, ThreeColumnSchema};
//!
//! let table = TableRegistry::<ThreeColumnSchema>::new();
//! let _ = table.column::<TFin::lit!(3 below 4)>();
//! ```
//!
//! A row's length is part of its type, so a short row is rejected:
//!
//! ```compile_fail
//! use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<FourColumnSchema>::new();
//! table.insert_row(row![1_i64]);
//! ```
//!
//! A row's cells are typed by the schema, so a `String` in the `Int` column is
//! rejected:
//!
//! ```compile_fail
//! use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<FourColumnSchema>::new();
//! table.insert_row(row![String::from("bad"), None, String::from("a"), true]);
//! ```
//!
//! Nullability is part of the cell type, so `None` in a non-nullable column is
//! rejected:
//!
//! ```compile_fail
//! use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<FourColumnSchema>::new();
//! table.insert_row(row![None, None, String::from("a"), true]);
//! ```
//!
//! A table's schema is part of its type, so two registries with different
//! schemas are not interchangeable:
//!
//! ```compile_fail
//! use du_t3_example_registry::{FourColumnSchema, IdOnlySchema, TableRegistry};
//!
//! fn expect_four_columns(_: &TableRegistry<FourColumnSchema>) {}
//!
//! let table = TableRegistry::<IdOnlySchema>::new();
//! expect_four_columns(&table);
//! ```
//!
//! A concrete column must implement every required `ColSpec::Interface` item,
//! including its representation:
//!
//! ```compile_fail
//! use du_t3_example_registry::ColSpec;
//!
//! struct Incomplete;
//!
//! impl ColSpec::Interface for Incomplete {
//!     const NAME: &'static str = "incomplete";
//! }
//! ```

#![forbid(unsafe_code)]

pub mod column;
pub mod kind;
pub mod lens;
pub mod schema;
pub mod storage;
pub mod table;

pub use column::{ColumnBuf, ColumnView};
pub use kind::{ColKind, ColRepr, NullableType, WrapType};
pub use lens::{ColLens, Focus, FocusHead, FocusStep, HeadLens, TailLens};
pub use schema::{
    ActiveCol, CellOf, ColIndex, ColSpec, FourColumnSchema, IdCol, IdOnlySchema, NameCol,
    NullableCount, RowWidth, SchemaLen, ScoreCol, Select, ThreeColumnSchema,
};
pub use storage::{
    BuildSchemaOps, Columns, ConsSchemaOps, Row, SchemaCols, SchemaOps, SchemaRow,
};
pub use table::TableRegistry;
