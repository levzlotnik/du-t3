//! Schema-driven storage registry, where `du_t3::program!` computes each
//! table's row width and nullability count from a type-level schema while the
//! runtime columns stay ordinary Rust buffers.
//!
//! The crate pairs a *type-level* schema with a heterogeneous runtime table:
//!
//! * [`ColKind`] classifies a column as `Int`, `Float`, `Text`, or `Flag`; its
//!   `ByteWidth` operation assigns each kind a fixed width and `EqKind`
//!   compares two kinds.
//! * [`ColSpec`] is a stateful `zstruct` describing one column: its kind, its
//!   nullability, its name, and the runtime buffer methods. Every schema term
//!   is a point judgement such as `ColSpec::Data<IdCol>`, and every such point
//!   dispatches through the auto-emitted `ColSpec::AsDynTrait`.
//! * [`RowWidth`] sums the byte widths of every column in a `TVec` schema, and
//!   [`NullableCount`] counts its nullable columns, both by recursion over the
//!   type-level vector.
//! * [`TableRegistry`] pairs a `TVec<ColSpec, N>` schema with a runtime
//!   `Vec<Box<dyn ColSpec::AsDynTrait>>` built in exact schema order by
//!   [`BuildColumns`]. Its [`TableRegistry::column`] method accepts only a
//!   [`TFin`] index bounded by the schema length, so an out-of-bounds column
//!   access never compiles.
//!
//! The opening imports demonstrate that `du_t3::std::*` never shadows Rust's
//! prelude `Vec`, `Option`, or `Result`: every type-level domain carries the
//! `T*` prefix, so the runtime code below uses the ordinary prelude names
//! unchanged.
//!
//! # A complete registry
//!
//! ```
//! use du_t3::std::TFin;
//! use du_t3_example_registry::{Cell, FourColumnSchema, TableRegistry};
//!
//! let mut table = TableRegistry::<FourColumnSchema>::new();
//! assert_eq!(table.col_count(), 4);
//! assert_eq!(table.row_byte_width(), 29);
//! assert_eq!(table.nullable_count(), 1);
//!
//! table
//!     .insert_row(vec![
//!         Cell::Int(1),
//!         Cell::Null,
//!         Cell::Text(String::from("alice")),
//!         Cell::Flag(true),
//!     ])
//!     .expect("a valid row is accepted");
//!
//! assert_eq!(table.column::<TFin::lit!(0 below 4)>().format_cell(0), Some(String::from("1")));
//! assert_eq!(table.column::<TFin::lit!(1 below 4)>().format_cell(0), Some(String::from("NULL")));
//! assert_eq!(table.column::<TFin::lit!(2 below 4)>().format_cell(0), Some(String::from("alice")));
//! assert_eq!(table.column::<TFin::lit!(3 below 4)>().format_cell(0), Some(String::from("true")));
//! assert_eq!(
//!     table.describe_schema(),
//!     vec![
//!         String::from("id:Int (nullable=false, rows=1)"),
//!         String::from("score:Float (nullable=true, rows=1)"),
//!         String::from("name:Text (nullable=false, rows=1)"),
//!         String::from("active:Flag (nullable=false, rows=1)"),
//!     ]
//! );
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
//! A table's schema is part of its type, so two registries with different
//! schemas are not interchangeable:
//!
//! ```compile_fail
//! use du_t3_example_registry::{
//!     FourColumnSchema, IdOnlySchema, TableRegistry,
//! };
//!
//! fn expect_four_columns(_: &TableRegistry<FourColumnSchema>) {}
//!
//! let table = TableRegistry::<IdOnlySchema>::new();
//! expect_four_columns(&table);
//! ```
//!
//! A concrete column must implement every required `ColSpec::Interface` item,
//! including its kind and its name:
//!
//! ```compile_fail
//! use du_t3_example_registry::{Cell, ColSpec};
//!
//! struct IncompleteColumn;
//!
//! impl ColSpec::Interface for IncompleteColumn {
//!     fn col_name(&self) -> &'static str {
//!         "incomplete"
//!     }
//!
//!     fn kind_tag(&self) -> &'static str {
//!         "Int"
//!     }
//!
//!     fn is_nullable(&self) -> bool {
//!         false
//!     }
//!
//!     fn row_count(&self) -> usize {
//!         0
//!     }
//!
//!     fn push_cell(&mut self, _cell: Cell) -> Result<(), String> {
//!         Ok(())
//!     }
//!
//!     fn format_cell(&self, _row: usize) -> Option<String> {
//!         None
//!     }
//! }
//! ```

du_t3::setup!();
use du_t3::std::*;

/// A runtime cell value stored in a column buffer.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    /// A signed integer cell.
    Int(i64),
    /// A single-precision floating-point cell.
    Float(f32),
    /// A text cell.
    Text(String),
    /// A boolean cell.
    Flag(bool),
    /// A SQL `NULL` cell, accepted only by nullable columns.
    Null,
}

du_t3::program! {
    /// The four runtime column kinds.
    zenum ColKind {
        Int,
        Float,
        Text,
        Flag,
    }

    impl ColKind {
        /// The fixed byte width of a column kind.
        zfn ByteWidth<Self>: TNat::AsTrait {
            use ColKind::intro::*;
            match Self {
                Int => TNat::lit!(8),
                Float => TNat::lit!(4),
                Text => TNat::lit!(16),
                Flag => TNat::lit!(1),
            }
        }

        /// Whether two column kinds are equal.
        zfn EqKind<Self, Other: ColKind::AsTrait>: TBool::AsTrait {
            use ColKind::intro::*;
            match Self {
                Int => match Other {
                    Int => TBool::True,
                    Float => TBool::False,
                    Text => TBool::False,
                    Flag => TBool::False,
                },
                Float => match Other {
                    Int => TBool::False,
                    Float => TBool::True,
                    Text => TBool::False,
                    Flag => TBool::False,
                },
                Text => match Other {
                    Int => TBool::False,
                    Float => TBool::False,
                    Text => TBool::True,
                    Flag => TBool::False,
                },
                Flag => match Other {
                    Int => TBool::False,
                    Float => TBool::False,
                    Text => TBool::False,
                    Flag => TBool::True,
                },
            }
        }

        /// Runtime reification of a column kind as its diagnostic tag.
        pub trait Reify {
            /// The kind's stable runtime tag.
            const TAG: &'static str;
        }

        /// The `Int` kind tag.
        impl Reify for Int {
            const TAG: &'static str = "Int";
        }

        /// The `Float` kind tag.
        impl Reify for Float {
            const TAG: &'static str = "Float";
        }

        /// The `Text` kind tag.
        impl Reify for Text {
            const TAG: &'static str = "Text";
        }

        /// The `Flag` kind tag.
        impl Reify for Flag {
            const TAG: &'static str = "Flag";
        }

        /// Reifies a column kind as its runtime tag.
        pub const fn tag<K: Reify>() -> &'static str {
            K::TAG
        }
    }

    /// One column of a table schema: its kind, its nullability, its name, and
    /// the runtime buffer methods every concrete column implements.
    zstruct ColSpec {
        /// The column's runtime cell kind.
        type Kind: ColKind::AsTrait;
        /// Whether the column accepts `Cell::Null`.
        type Nullable: TBool::AsTrait;
        /// The column's schema name.
        const NAME: &'static str;
        /// The column's schema name.
        fn col_name(&self) -> &'static str;
        /// The column kind's runtime tag.
        fn kind_tag(&self) -> &'static str;
        /// Whether the column accepts `Cell::Null`.
        fn is_nullable(&self) -> bool;
        /// The number of rows currently stored.
        fn row_count(&self) -> usize;
        /// Appends one validated cell to the column.
        fn push_cell(&mut self, cell: Cell) -> Result<(), String>;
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

    /// The sum of the fixed byte widths of every column in the schema `S`.
    zfn RowWidth<S: TVec::AsTrait<ColSpec::AsType>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
            VNil<ColSpec::AsType> => TNat::Zero,
            VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
                TNat::Add::Call<
                    ColKind::ByteWidth::Call<Head::Kind>,
                    RowWidth::Call<Tail>,
                >,
        }
    }

    /// The number of nullable columns in the schema `S`.
    zfn NullableCount<S: TVec::AsTrait<ColSpec::AsType>>: TNat::AsTrait {
        use du_t3::std::TVec::intro::*;
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
            VNil<ColSpec::AsType> => TNat::Zero,
            VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
                match Head::Nullable as TBool::AsTrait {
                    TBool::True => TNat::Succ<NullableCount::Call<Tail>>,
                    TBool::False => NullableCount::Call<Tail>,
                },
        }
    }
}

impl<I: ColSpec::Interface + Default> Default for ColSpec::Data<I> {
    fn default() -> Self {
        ColSpec::Data::new(I::default())
    }
}

/// A non-nullable `Int` column named `id`.
#[derive(Debug, Default)]
pub struct IdCol {
    rows: Vec<i64>,
}

impl ColSpec::Interface for IdCol {
    type Kind = ColKind::Int;
    type Nullable = TBool::False;
    const NAME: &'static str = "id";

    fn col_name(&self) -> &'static str {
        Self::NAME
    }

    fn kind_tag(&self) -> &'static str {
        ColKind::tag::<ColKind::Int>()
    }

    fn is_nullable(&self) -> bool {
        TBool::to_bool::<TBool::False>()
    }

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn push_cell(&mut self, cell: Cell) -> Result<(), String> {
        match cell {
            Cell::Int(value) => {
                self.rows.push(value);
                Ok(())
            }
            other => Err(rejected_cell(Self::NAME, "Int", false, &other)),
        }
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.rows.get(row).map(|value| value.to_string())
    }
}

/// A nullable `Float` column named `score`.
#[derive(Debug, Default)]
pub struct ScoreCol {
    rows: Vec<Option<f32>>,
}

impl ColSpec::Interface for ScoreCol {
    type Kind = ColKind::Float;
    type Nullable = TBool::True;
    const NAME: &'static str = "score";

    fn col_name(&self) -> &'static str {
        Self::NAME
    }

    fn kind_tag(&self) -> &'static str {
        ColKind::tag::<ColKind::Float>()
    }

    fn is_nullable(&self) -> bool {
        TBool::to_bool::<TBool::True>()
    }

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn push_cell(&mut self, cell: Cell) -> Result<(), String> {
        match cell {
            Cell::Float(value) => {
                self.rows.push(Some(value));
                Ok(())
            }
            Cell::Null => {
                self.rows.push(None);
                Ok(())
            }
            other => Err(rejected_cell(Self::NAME, "Float", true, &other)),
        }
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.rows.get(row).map(|value| match value {
            Some(number) => number.to_string(),
            None => String::from("NULL"),
        })
    }
}

/// A non-nullable `Text` column named `name`.
#[derive(Debug, Default)]
pub struct NameCol {
    rows: Vec<String>,
}

impl ColSpec::Interface for NameCol {
    type Kind = ColKind::Text;
    type Nullable = TBool::False;
    const NAME: &'static str = "name";

    fn col_name(&self) -> &'static str {
        Self::NAME
    }

    fn kind_tag(&self) -> &'static str {
        ColKind::tag::<ColKind::Text>()
    }

    fn is_nullable(&self) -> bool {
        TBool::to_bool::<TBool::False>()
    }

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn push_cell(&mut self, cell: Cell) -> Result<(), String> {
        match cell {
            Cell::Text(value) => {
                self.rows.push(value);
                Ok(())
            }
            other => Err(rejected_cell(Self::NAME, "Text", false, &other)),
        }
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.rows.get(row).cloned()
    }
}

/// A non-nullable `Flag` column named `active`.
#[derive(Debug, Default)]
pub struct ActiveCol {
    rows: Vec<bool>,
}

impl ColSpec::Interface for ActiveCol {
    type Kind = ColKind::Flag;
    type Nullable = TBool::False;
    const NAME: &'static str = "active";

    fn col_name(&self) -> &'static str {
        Self::NAME
    }

    fn kind_tag(&self) -> &'static str {
        ColKind::tag::<ColKind::Flag>()
    }

    fn is_nullable(&self) -> bool {
        TBool::to_bool::<TBool::False>()
    }

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn push_cell(&mut self, cell: Cell) -> Result<(), String> {
        match cell {
            Cell::Flag(value) => {
                self.rows.push(value);
                Ok(())
            }
            other => Err(rejected_cell(Self::NAME, "Flag", false, &other)),
        }
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.rows.get(row).map(|value| value.to_string())
    }
}

/// The type-level schema of a table with `id`, `score`, `name`, and `active`
/// columns.
pub type FourColumnSchema = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<ActiveCol>
];

/// A three-column schema used to show bounded column indexing.
pub type ThreeColumnSchema =
    TVec::lit![ColSpec::AsType; ColSpec::Data<IdCol>, ColSpec::Data<ScoreCol>, ColSpec::Data<NameCol>];

/// A single-column schema used to show that schemas are not interchangeable.
pub type IdOnlySchema = TVec::lit![ColSpec::AsType; ColSpec::Data<IdCol>];

/// Type-level schema construction: a schema `S` builds one runtime column per
/// element, in exact schema order.
pub trait BuildColumns: TVec::AsTrait<ColSpec::AsType> {
    /// Builds the runtime columns of `Self` in schema order.
    fn build_columns() -> Vec<Box<dyn ColSpec::AsDynTrait>>;
}

impl BuildColumns for TVec::VNil<ColSpec::AsType> {
    fn build_columns() -> Vec<Box<dyn ColSpec::AsDynTrait>> {
        Vec::new()
    }
}

impl<Head, Tail> BuildColumns for TVec::VCons<ColSpec::AsType, Head, Tail>
where
    Head: ColSpec::AsTrait + Default + 'static,
    Tail: BuildColumns,
{
    fn build_columns() -> Vec<Box<dyn ColSpec::AsDynTrait>> {
        let mut columns: Vec<Box<dyn ColSpec::AsDynTrait>> =
            vec![Box::new(Head::default())];
        columns.extend(<Tail as BuildColumns>::build_columns());
        columns
    }
}

/// A heterogeneous runtime table whose schema is the type-level vector `S`.
pub struct TableRegistry<S: TVec::AsTrait<ColSpec::AsType>> {
    cols: Vec<Box<dyn ColSpec::AsDynTrait>>,
    schema: core::marker::PhantomData<S>,
}

impl<S: BuildColumns> TableRegistry<S> {
    /// Builds a table whose runtime columns exactly match the schema `S`.
    pub fn new() -> Self {
        Self {
            cols: <S as BuildColumns>::build_columns(),
            schema: core::marker::PhantomData,
        }
    }
}

impl<S: TVec::AsTrait<ColSpec::AsType>> TableRegistry<S> {
    /// The number of columns declared by the schema.
    pub fn col_count(&self) -> usize
    where
        S::N: TNat::Reify,
    {
        TNat::to_usize::<S::N>()
    }

    /// The sum of the fixed byte widths of the schema's columns.
    pub fn row_byte_width(&self) -> usize
    where
        RowWidth::Body: RowWidth::Eval<S>,
        RowWidth::Call<S>: TNat::Reify,
    {
        TNat::to_usize::<RowWidth::Call<S>>()
    }

    /// The number of nullable columns declared by the schema.
    pub fn nullable_count(&self) -> usize
    where
        NullableCount::Body: NullableCount::Eval<S>,
        NullableCount::Call<S>: TNat::Reify,
    {
        TNat::to_usize::<NullableCount::Call<S>>()
    }

    /// The column at the bounded index `I`; the bound `I::N = S::N` makes an
    /// out-of-bounds index a compile-time error.
    pub fn column<I: TFin::AsTrait<N = S::N> + TFin::Reify>(&self) -> &dyn ColSpec::AsDynTrait {
        &*self.cols[TFin::to_usize::<I>()]
    }

    /// Inserts one row after validating its length, cell variants, and
    /// nullability. A rejected row leaves every column unchanged.
    pub fn insert_row(&mut self, cells: Vec<Cell>) -> Result<(), String>
    where
        S::N: TNat::Reify,
    {
        if cells.len() != self.col_count() {
            return Err(format!(
                "row has {} cells but the schema expects {}",
                cells.len(),
                self.col_count(),
            ));
        }
        for (index, (column, cell)) in self.cols.iter().zip(cells.iter()).enumerate() {
            if !cell_fits(column.kind_tag(), column.is_nullable(), cell) {
                return Err(format!(
                    "column {index} (`{}`, {}, nullable={}) rejects cell {cell:?}",
                    column.col_name(),
                    column.kind_tag(),
                    column.is_nullable(),
                ));
            }
        }
        for (column, cell) in self.cols.iter_mut().zip(cells) {
            column.push_cell(cell)?;
        }
        Ok(())
    }

    /// Describes every column through heterogeneous `AsDynTrait` dispatch.
    pub fn describe_schema(&self) -> Vec<String> {
        self.cols.iter().map(|column| column.summary()).collect()
    }
}

/// Whether `cell` fits a column with the given runtime kind tag and
/// nullability.
fn cell_fits(kind_tag: &str, nullable: bool, cell: &Cell) -> bool {
    match cell {
        Cell::Null => nullable,
        Cell::Int(_) => kind_tag == "Int",
        Cell::Float(_) => kind_tag == "Float",
        Cell::Text(_) => kind_tag == "Text",
        Cell::Flag(_) => kind_tag == "Flag",
    }
}

/// The error reported when a cell's variant or nullability does not match a
/// column.
fn rejected_cell(name: &str, kind_tag: &str, nullable: bool, cell: &Cell) -> String {
    if matches!(cell, Cell::Null) {
        format!("column `{name}` is not nullable, but got Cell::Null")
    } else {
        format!(
            "column `{name}` expects a {kind_tag} cell (nullable={nullable}), but got {cell:?}"
        )
    }
}
