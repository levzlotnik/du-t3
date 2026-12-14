# Showcase: Statically Typed Columnar Table (`examples/registry`)

[`examples/registry`](../../examples/registry) builds an in-memory, statically typed columnar database table where **`#![forbid(unsafe_code)]`** is enforced at the crate root, **zero plain Rust `trait`s** exist, and every schema property — column count, fixed row byte width, nullable column count, row cell types, and bounded column access — is proved at compile time by `du-t3`.

Two tables with different schemas have distinct Rust types, inserting a row with the wrong cell type or missing `Option<...>` wrapper fails to compile, and borrowing column `Ix` (`table.column::<TFin::lit!(1 below 4)>()`) returns an exact typed slice (`&[Option<f32>]`) in O(1) direct struct field accesses with **zero runtime loop** and **zero `Option` fallback**.

---

## 1. Acyclic 7-Module Architecture

```mermaid
flowchart TD
    kind["<code>kind.rs</code><br/><code>ColKind</code> · <code>NullableType</code> · <code>WrapType</code> · <code>ColRepr</code> · <code>ColKind::Repr</code>"]
    schema["<code>schema.rs</code><br/><code>ColSpec</code> · <code>RowWidth</code> · <code>NullableCount</code> · <code>ColIndex</code> · <code>Select</code><br/>4-line declarative columns (<code>IdCol</code>, <code>ScoreCol</code>, <code>NameCol</code>, <code>ActiveCol</code>)"]
    column["<code>column.rs</code><br/><code>ColumnView</code> (+ auto <code>AsDynTrait</code>) · homogeneous <code>ColumnBuf&lt;C&gt;</code>"]
    storage["<code>storage.rs</code><br/>stateful GADT <code>Row&lt;S&gt;</code> &amp; <code>Columns&lt;S&gt;</code> · <code>SchemaOps</code> · <code>BuildSchemaOps</code> · <code>row![]</code>"]
    lens["<code>lens.rs</code><br/><code>ColLens&lt;S&gt;</code> · <code>HeadLens</code> / <code>TailLens</code> · <code>Focus</code> / <code>FocusHead</code> / <code>FocusStep</code>"]
    table["<code>table.rs</code><br/><code>TableRegistry&lt;S&gt;</code>: infallible <code>column::&lt;Ix&gt;()</code> · <code>column_view::&lt;Ix&gt;()</code> · <code>insert_row</code>"]

    kind --> schema
    schema --> column
    column --> storage
    storage --> lens
    lens --> table
    storage --> table
```

---

## 2. Factoring Nullability Once (`src/kind.rs`)

Each column has a `ColKind` (`Int`, `Float`, `Text`, `Flag`) and a `Nullable: TBool` flag. Rather than duplicating 8 separate `(Kind × Nullable)` cases, `kind.rs` factors nullability into `zstruct NullableType` + `zfn WrapType<T: Display, Nullable: TBool>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// The four runtime column kinds.
    zenum ColKind { Int, Float, Text, Flag }

    /// Runtime cell type together with its nullability and formatter.
    zstruct NullableType {
        type Ty;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::Ty) -> String;
    }

    /// Maps `T` -> `Option<T>` when `Nullable == True`, else `T`.
    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::AsTrait>: NullableType::AsTrait {
        match Nullable {
            TBool::True => NullableType::AsTrait {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(value) => value.to_string(),
                        None => String::from("NULL"),
                    }
                }
            },
            TBool::False => NullableType::AsTrait {
                type Ty = T;
                const IS_NULLABLE: bool = false;
                fn format_value(cell: &T) -> String {
                    cell.to_string()
                }
            },
        }
    }

    /// The resolved representation of one column (unbounded Rust `type CellTy;`).
    zstruct ColRepr {
        type Kind: ColKind::AsTrait;
        type Nullable: TBool::AsTrait;
        type CellTy;
        const KIND_TAG: &'static str;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::CellTy) -> String;
    }
}
```

Inside `impl ColKind`, `ByteWidth` maps each kind to its fixed byte width (`Int -> 8`, `Float -> 4`, `Text -> 16`, `Flag -> 1`), and `Repr<Self, Nullable>` uses a compute block (`let NullTy = WrapType::Call<..., Nullable>;`) in just **4 clean arms**:

```rust,compiles
ColKind::Float => {
    let NullTy: NullableType::AsTrait = WrapType::Call<f32, Nullable>;
    ColRepr::AsTrait {
        type Kind = ColKind::Float;
        type Nullable = Nullable;
        type CellTy = NullTy::Ty;
        const KIND_TAG: &'static str = "Float";
        const IS_NULLABLE: bool = NullTy::IS_NULLABLE;
        fn format_value(cell: &Self::CellTy) -> String {
            NullTy::format_value(cell)
        }
    }
}
```

Because `ColRepr` resolves `CellTy` once, a nullable `Float` (`Option<f32>`) and a non-nullable `Float` (`f32`) share every single downstream buffer, row, lens, and table method!

---

## 3. Four-Line Declarative Columns & Schema Algebra (`src/schema.rs`)

A `ColSpec` pairs a computed `ColRepr` with a `const NAME: &'static str`:

```rust,compiles
du_t3::program! {
    zstruct ColSpec {
        type Repr: ColRepr::AsTrait;
        const NAME: &'static str;
    }

    /// Sums fixed byte widths across every column in schema `S`.
    zfn RowWidth<S: TVec::AsTrait<ColSpec::AsType>>: TNat::AsTrait {
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
            TVec::VNil<ColSpec::AsType> => TNat::Zero,
            TVec::VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
                TNat::Add::Call<
                    ColKind::ByteWidth::Call<ColRepr::Kind<ColSpec::Repr<Head>>>,
                    RowWidth::Call<Tail>,
                >,
        }
    }

    /// Counts nullable columns in schema `S`.
    zfn NullableCount<S: TVec::AsTrait<ColSpec::AsType>>: TNat::AsTrait {
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
            TVec::VNil<ColSpec::AsType> => TNat::Zero,
            TVec::VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
                match ColRepr::Nullable<ColSpec::Repr<Head>> as TBool::AsTrait {
                    TBool::True => TNat::Succ<NullableCount::Call<Tail>>,
                    TBool::False => NullableCount::Call<Tail>,
                },
        }
    }
}
```

Each concrete column is just four declarative lines:

```rust,compiles
pub struct IdCol;
impl ColSpec::Interface for IdCol {
    type Repr = ColKind::Repr::Call<ColKind::Int, TBool::False>;
    const NAME: &'static str = "id";
}

pub struct ScoreCol;
impl ColSpec::Interface for ScoreCol {
    type Repr = ColKind::Repr::Call<ColKind::Float, TBool::True>;
    const NAME: &'static str = "score";
}

pub type FourColumnSchema = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<ActiveCol>,
];
```

`schema.rs` also defines `ColIndex<Bound>` and `Select<Len, S, Indices>` so you can project or reorder any compile-time subset of columns by bounded `TFin` indices!

---

## 4. Homogeneous Buffers & Stateful Schema-Indexed Storage (`src/column.rs`, `src/storage.rs`)

### `column.rs`: `ColumnBuf<C>` + Automatic `ColumnView::AsDynTrait`

`ColumnBuf<C: ColSpec::AsTrait>` stores a plain `Vec<CellOf<C>>` and implements `ColumnView::Interface` (whose inherited `summary(&self)` default method and auto-generated `ColumnView::AsDynTrait` let callers inspect heterogeneous columns uniformly).

### `storage.rs`: Stateful `Row` & `Columns` GADTs + `SchemaOps`

Both `Row` and `Columns` are **stateful `zenum`s indexed by `S: TVec<ColSpec>`** — no `Vec<Box<dyn ...>>`, no runtime downcasts:

```rust,compiles
du_t3::program! {
    /// A runtime row whose GADT index is the exact schema `S`.
    zenum Row: <S: TVec::AsTrait<ColSpec::AsType>> -> Type {
        Empty => Row::AsTrait<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::AsTrait,
            Tail: TVec::AsTrait<ColSpec::AsType>,
            Rest: Row::AsTrait<S = Tail>,
        > {
            value: CellOf<Head>,
            rest: Rest,
        } => Row::AsTrait<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }

    /// Runtime column storage whose GADT index is the exact schema `S`.
    zenum Columns: <S: TVec::AsTrait<ColSpec::AsType>> -> Type {
        Empty => Columns::AsTrait<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::AsTrait,
            Tail: TVec::AsTrait<ColSpec::AsType>,
            Rest: Columns::AsTrait<S = Tail>,
        > {
            col: ColumnView::Data<ColumnBuf<Head>>,
            rest: Rest,
        } => Columns::AsTrait<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }

    /// Schema-driven runtime storage operations (`new_cols`, `push_row`, `row_count`, `visit_views`).
    zstruct SchemaOps<S: TVec::AsTrait<ColSpec::AsType>> {
        type Cols: Columns::AsTrait<S = S>;
        type Row: crate::storage::Row::AsTrait<S = S>;
        fn new_cols() -> Self::Cols;
        fn push_row(cols: &mut Self::Cols, row: Self::Row);
        fn row_count(cols: &Self::Cols) -> usize;
        fn visit_views<F: FnMut(&dyn ColumnView::AsDynTrait)>(cols: &Self::Cols, f: &mut F);
    }
}
```

`BuildSchemaOps::Call<S>` returns an inline `SchemaOps::AsTrait` literal on `VNil` and `SchemaOps::Data<..., ConsSchemaOps<Head, Tail, BuildSchemaOps::Call<Tail>>>` on `VCons`. Meanwhile, the tiny `row![]` macro expands `row![1_i64, None, String::from("ada"), true]` straight into nested `Row::Cons::new(...)` calls!

---

## 5. Static Zero-Cost Column Lenses (`src/lens.rs`)

Instead of walking `Columns` at runtime with a `usize` counter returning `Option`, `lens.rs` computes a compile-time `ColLens<S>` for any bounded index `Ix: TFin<N = S::N>`:

```rust,compiles
du_t3::program! {
    zstruct ColLens<S: TVec::AsTrait<ColSpec::AsType>> {
        type Spec: ColSpec::AsTrait + 'static;
        type Columns: crate::storage::Columns::AsTrait<S = S>;
        fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
    }

    /// Steps past the head column using cross-crate GADT arm-field ATB refinement (`Tail: TVec<..., N = K>`).
    zfn FocusStep<
        K: TNat::AsTrait,
        Prev: TFin::AsTrait<N = K>,
        S: TVec::AsTrait<ColSpec::AsType, N = TNat::Succ<K>>,
    >: ColLens::AsTrait<S> {
        use du_t3::std::TVec::intro::*;
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<ColSpec::AsType> => !,
            VCons<
                ColSpec::AsType,
                Head: ColSpec::AsTrait,
                Tail: TVec::AsTrait<ColSpec::AsType, N = K>,
            > => ColLens::Data<
                TVec::VCons<ColSpec::AsType, Head, Tail>,
                TailLens<Head, Tail, Focus::Call<Tail, Prev>>,
            >,
        }
    }

    zfn Focus<
        S: TVec::AsTrait<ColSpec::AsType, N = Ix::N>,
        Ix: TFin::AsTrait,
    >: ColLens::AsTrait<S> {
        use du_t3::std::TFin::intro::*;
        match Ix as TFin::AsTrait<N: TNat::AsTrait = Ix::N> {
            FZero<K: TNat::AsTrait> => FocusHead::Call<K, S>,
            FSucc<Prev: TFin::AsTrait> => FocusStep::Call<Prev::N, Prev, S>,
        }
    }
}
```

Notice the `+ 'static` on `ColLens::Spec` (narrowed via compound arm-field bound `Head: ColSpec::AsTrait + 'static` in `FocusHead`): because `ColSpec` witnesses are pure compile-time metadata ZSTs, adding `+ 'static` eliminates any `E0311` borrow-lifetime noise on `TableRegistry::column(&self)` and `column_view(&self)`!

---

## 6. End-to-End Usage & Compile-Time Rejections (`src/table.rs`)

### Working With `TableRegistry<S>`

```rust,compiles
use du_t3::std::TFin;
use du_t3_example_registry::{row, FourColumnSchema, TableRegistry};

let mut table = TableRegistry::<FourColumnSchema>::new();
assert_eq!(table.col_count(), 4);
assert_eq!(table.row_byte_width(), 29);   // 8 (Int) + 4 (Float) + 16 (Text) + 1 (Flag)
assert_eq!(table.nullable_count(), 1);    // only `score` is nullable

table.insert_row(row![1_i64, None, String::from("ada"), true]);
table.insert_row(row![2_i64, Some(9.5_f32), String::from("grace"), false]);
assert_eq!(table.row_count(), 2);

// 1. Infallible statically typed column slices — exact Rust types, zero casts, zero Option!
let ids: &[i64]           = table.column::<TFin::lit!(0 below 4)>();
let scores: &[Option<f32>] = table.column::<TFin::lit!(1 below 4)>();
let names: &[String]      = table.column::<TFin::lit!(2 below 4)>();
let flags: &[bool]        = table.column::<TFin::lit!(3 below 4)>();
assert_eq!(ids, &[1, 2]);
assert_eq!(scores, &[None, Some(9.5)]);
assert_eq!(names, &[String::from("ada"), String::from("grace")]);
assert_eq!(flags, &[true, false]);

// 2. Infallible erased `&dyn ColumnView::AsDynTrait` view & column name via the same lens:
assert_eq!(table.column_name::<TFin::lit!(1 below 4)>(), "score");
assert_eq!(
    table.column_view::<TFin::lit!(1 below 4)>().summary(),
    "score:Float (nullable=true, rows=2)"
);

// 3. Formatted cells across all columns (absent cells render as "NULL"):
assert_eq!(
    table.cells(),
    vec![
        vec!["1", "2"],
        vec!["NULL", "9.5"],
        vec!["ada", "grace"],
        vec!["true", "false"],
    ]
);
```

### Schema Violations Rejected at Compile Time

```rust,does_not_compile
// 1. Wrong cell type (`&str` where column 0 requires `i64`):
table.insert_row(row!["bad", None, String::from("ada"), true]);

// 2. Bare `f32` where nullable column 1 requires `Option<f32>`:
table.insert_row(row![1_i64, 9.5_f32, String::from("ada"), true]);

// 3. Wrong arity (3 cells for a 4-column schema):
table.insert_row(row![1_i64, None, String::from("ada")]);

// 4. Out-of-bounds index (rejected at macro expansion by `builtin_fin_lit!`):
let _ = table.column::<TFin::lit!(4 below 4)>();

// 5. Wrong bound (`TFin<N = 3>` on a 4-column table):
let _ = table.column::<TFin::lit!(0 below 3)>();
```
