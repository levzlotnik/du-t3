# Showcase: Statically Typed Columnar Table (`examples/registry`)

[`examples/registry`](https://github.com/levzlotnik/du-t3/tree/main/examples/registry) builds an in-memory, statically typed columnar database table where **`#![forbid(unsafe_code)]`** is enforced at the crate root, no hand-written plain Rust `trait`s exist, and every schema property (column count, fixed row byte width, nullable column count, row cell types, and bounded column access) is checked at compile time by `du-t3`.

Two tables with different schemas have distinct Rust types, inserting a row with the wrong cell type or missing `Option<...>` wrapper fails to compile, and borrowing column `Ix` (`table.column::<TFin::lit!(1 below 4)>()`) returns an exact typed slice (`&[Option<f32>]`) via direct struct field accesses without any runtime loop or `Option` fallback.

---

## 1. Acyclic 6-Module Architecture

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

Each column has a `ColKind` (`Int`, `Float`, `Text`, `Flag`) and a `Nullable: TBool` flag. Rather than duplicating 8 separate `(Kind × Nullable)` cases, `kind.rs` factors nullability into `zstruct NullableType` + `zfn WrapType<T: Display, Nullable: TBool::Value>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TBool;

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
    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::Value>: NullableType::Value {
        match Nullable {
            TBool::True => NullableType::Value {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(value) => value.to_string(),
                        None => String::from("NULL"),
                    }
                }
            },
            TBool::False => NullableType::Value {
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
        type Kind: ColKind::Value;
        type Nullable: TBool::Value;
        type CellTy;
        const KIND_TAG: &'static str;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::CellTy) -> String;
    }
}
```

Inside `impl zenum ColKind`, `ByteWidth` maps each kind to its fixed byte width (`Int -> 8`, `Float -> 4`, `Text -> 16`, `Flag -> 1`), and `Repr<Self, Nullable>` calls `WrapType` once per arm in 4 arms:

```rust
ColKind::Float => {
    let NullTy: NullableType::Value = WrapType<f32, Nullable>;
    ColRepr::Value {
        type Kind = ColKind::Float;
        type Nullable = Nullable;
        type CellTy = NullableType::Ty<NullTy>;
        const KIND_TAG: &'static str = "Float";
        const IS_NULLABLE: bool = <NullTy as NullableType::Value>::IS_NULLABLE;
        fn format_value(cell: &Self::CellTy) -> String {
            <NullTy as NullableType::Value>::format_value(cell)
        }
    }
}
```

Because `ColRepr` resolves `CellTy` once, a nullable `Float` (`Option<f32>`) and a non-nullable `Float` (`f32`) share every downstream buffer, row, lens, and table method.

---

## 3. Four-Line Declarative Columns & Schema Algebra (`src/schema.rs`)

A `ColSpec` pairs a computed `ColRepr` with a `const NAME: &'static str`:

```rust
du_t3::program! {
    extern { TNat::Add, ColKind::ByteWidth, TVec::Index } is zfn;

    zstruct ColSpec {
        type Repr: ColRepr::Value;
        const NAME: &'static str;
    }

    /// Sums fixed byte widths across every column in schema `S`.
    zfn RowWidth<S: TVec::Value<ColSpec::AsType>>: TNat::Value {
        match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> {
            TVec::VNil<ColSpec::AsType> => TNat::Zero,
            TVec::VCons<ColSpec::AsType, Head: ColSpec::Value, Tail: TVec::Value<ColSpec::AsType>> => {
                let K: ColKind::Value = ColRepr::Kind<ColSpec::Repr<Head>>;
                let W: TNat::Value = ColKind::ByteWidth<K>;
                let Rest: TNat::Value = RowWidth<Tail>;
                TNat::Add<W, Rest>
            },
        }
    }

    /// Counts nullable columns in schema `S`.
    zfn NullableCount<S: TVec::Value<ColSpec::AsType>>: TNat::Value {
        match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> {
            TVec::VNil<ColSpec::AsType> => TNat::Zero,
            TVec::VCons<ColSpec::AsType, Head: ColSpec::Value, Tail: TVec::Value<ColSpec::AsType>> =>
                match ColRepr::Nullable<ColSpec::Repr<Head>> as TBool::Value {
                    TBool::True => TNat::Succ<NullableCount<Tail>>,
                    TBool::False => NullableCount<Tail>,
                },
        }
    }
}
```

Each concrete column takes just four lines:

```rust
pub struct IdCol;
impl ColSpec::Interface for IdCol {
    type Repr = ColKind::Repr<ColKind::Int, TBool::False>;
    const NAME: &'static str = "id";
}

pub struct ScoreCol;
impl ColSpec::Interface for ScoreCol {
    type Repr = ColKind::Repr<ColKind::Float, TBool::True>;
    const NAME: &'static str = "score";
}

pub type FourColumnSchema = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<ActiveCol>
];
```

`schema.rs` also defines `CellOf<C>` (the Rust cell type of a column), `SchemaLen<S>`, the bounded-index witness `ColIndex<Bound>` (`type Ix: TFin::Value<N = Bound>`), and `Select<Len, S, Indices>` so you can project or reorder any compile-time subset of columns by `TVec::Index`.

---

## 4. Homogeneous Buffers & Stateful Schema-Indexed Storage (`src/column.rs`, `src/storage.rs`)

### `column.rs`: `ColumnBuf<C>` + Automatic `ColumnView::AsDynTrait`

`ColumnView` is the object-safe face of a column (`col_name`, `kind_tag`, `is_nullable`, `row_count`, `format_cell`, plus an inherited `summary()` default method), and `du_t3::program!` auto-emits **`ColumnView::AsDynTrait`** with a blanket implementation. `ColumnBuf<C: ColSpec::Value>` stores a plain `Vec<CellOf<C>>` and implements `ColumnView::Interface`, so callers can inspect heterogeneous columns uniformly through `&dyn ColumnView::AsDynTrait` while table code keeps the concrete `ColumnBuf<C>` type.

### `storage.rs`: Stateful `Row` & `Columns` GADTs + `SchemaOps`

Both `Row` and `Columns` are **stateful `zenum`s indexed by `S: TVec::Value<ColSpec::AsType>`**, avoiding `Vec<Box<dyn ...>>` and runtime downcasts:

```rust
du_t3::program! {
    /// A runtime row whose index is the schema it belongs to.
    zenum Row: <S: TVec::Value<ColSpec::AsType>> -> Type {
        Empty => Row::Value<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType>,
            Cell: Sized,
            Rest: Row::Value<S = Tail>,
        > {
            value: Cell,
            rest: Rest,
        } => Row::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }

    /// The runtime columns of a table whose index is its schema.
    zenum Columns: <S: TVec::Value<ColSpec::AsType>> -> Type {
        Empty => Columns::Value<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType>,
            Buf: ColumnView::Interface,
            Rest: Columns::Value<S = Tail>,
        > {
            col: ColumnView::Data<Buf>,
            rest: Rest,
        } => Columns::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }

    /// Schema-driven runtime storage operations.
    zstruct SchemaOps<S: TVec::Value<ColSpec::AsType>> {
        type Cols: Columns::Value<S = S>;
        type Row: crate::storage::Row::Value<S = S>;
        fn new_cols() -> Self::Cols;
        fn push_row(cols: &mut Self::Cols, row: Self::Row);
        fn row_count(cols: &Self::Cols) -> usize;
        fn visit_views<F: FnMut(&dyn ColumnView::AsDynTrait)>(cols: &Self::Cols, f: &mut F);
    }
}
```

`BuildSchemaOps<S>` returns an inline `SchemaOps::Value<TVec::VNil<ColSpec::AsType>> { ... }` literal on `VNil` (with `type Cols = Columns::Empty; type Row = Row::Empty;`) and the carrier `SchemaOps::Data<TVec::VCons<ColSpec::AsType, Head, Tail>, ConsSchemaOps<Head, Tail, BuildSchemaOps<Tail>>>` on `VCons`, where the hand-written `ConsSchemaOps` witness implements `SchemaOps::Interface<TVec::VCons<...>>`. The type aliases `SchemaCols<S>` / `SchemaRow<S>` project the two associated types, and the `row![]` macro expands `row![1_i64, None, String::from("ada"), true]` straight into nested `Row::Cons::new(...)` calls (`row![]` expands to `Row::Empty`).

---

## 5. Static Zero-Cost Column Lenses (`src/lens.rs`)

Instead of walking `Columns` at runtime with a `usize` counter returning `Option`, `lens.rs` computes a compile-time `ColLens<S>` for any bounded index `Ix: TFin::Value<N = S::N>`:

```rust
du_t3::program! {
    use crate::storage::BuildSchemaOps is zfn;

    zstruct ColLens<S: TVec::Value<ColSpec::AsType>> {
        type Spec: ColSpec::Value + 'static;
        type Columns: crate::storage::Columns::Value<S = S>;
        fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
    }

    /// Steps past the head column using cross-crate GADT arm-field associated type
    /// bound (ATB) refinement (`Tail: TVec::Value<ColSpec::AsType, N = K>`).
    zfn FocusStep<
        K: TNat::Value,
        Prev: TFin::Value<N = K>,
        S: TVec::Value<ColSpec::AsType, N = TNat::Succ<K>>,
    >: ColLens::Value<S> {
        use du_t3::std::TVec::intro::*;
        match S as TVec::Value<ColSpec::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<ColSpec::AsType> => !,
            VCons<
                ColSpec::AsType,
                Head: ColSpec::Value,
                Tail: TVec::Value<ColSpec::AsType, N = K>,
            > => ColLens::Data<
                TVec::VCons<ColSpec::AsType, Head, Tail>,
                TailLens<Head, Tail, Focus<Tail, Prev>>,
            >,
        }
    }

    zfn Focus<
        S: TVec::Value<ColSpec::AsType, N = Ix::N>,
        Ix: TFin::Value,
    >: ColLens::Value<S> {
        use du_t3::std::TFin::intro::*;
        match Ix as TFin::Value<N: TNat::Value = Ix::N> {
            FZero<K: TNat::Value> => FocusHead<K, S>,
            FSucc<Prev: TFin::Value> => FocusStep<Prev::N, Prev, S>,
        }
    }
}
```

The head and tail witnesses are plain zero-sized Rust structs implementing `ColLens::Interface<TVec::VCons<ColSpec::AsType, Head, Tail>>`: `HeadLens::get` borrows `&cols.col` directly, and `TailLens::get` recurses with `<Inner as ColLens::Value<Tail>>::get(&cols.rest)`.

The `+ 'static` bound on `ColLens::Spec` (added via `Head: ColSpec::Value + 'static` in `FocusHead`) is deliberate: because `ColSpec` witnesses are zero-sized compile-time metadata, bounding them with `+ 'static` avoids `E0311` borrow-lifetime errors on `TableRegistry::column(&self)` and `column_view(&self)`.

---

## 6. End-to-End Usage & Compile-Time Rejections (`src/table.rs`)

### Working With `TableRegistry<S>`

<div class="dtt-flow" data-preset="interop"
  data-titles="struct TableRegistry (outside: Expr)|impl inside program! (Value)|Call sites"
  data-legend="1:BuildSchemaOps bound|2:Focus lens bound|3:Reify schema metrics|4:Typed column access">

```rust,pane-rust
// Outside `du_t3::program!`, the struct bound uses `Expr`:
pub struct TableRegistry<S: TVec::Value<ColSpec::AsType>>
where
    /*[1*/BuildSchemaOps<S>: SchemaOps::Expr<S>,/*]*/
{
    cols: SchemaCols<S>,
}
```

```rust,pane-surface
du_t3::program! {
    use crate::lens::Focus is zfn;
    use crate::schema::{NullableCount, RowWidth} is zfn;
    use crate::storage::BuildSchemaOps is zfn;

    impl<S: TVec::Value<ColSpec::AsType>> TableRegistry<S>
    where
        /*[1*/BuildSchemaOps<S>: SchemaOps::Value<S>,/*]*/
    {
        pub fn new() -> Self {
            Self {
                cols: <BuildSchemaOps<S> as SchemaOps::Value<S>>::new_cols(),
            }
        }

        pub fn insert_row(&mut self, row: SchemaRow<S>) {
            <BuildSchemaOps<S> as SchemaOps::Value<S>>::push_row(
                &mut self.cols, row,
            );
        }

        /*[3*/pub fn row_byte_width(&self) -> usize
        where
            RowWidth<S>: TNat::Value,
            Eval<RowWidth<S>>: TNat::Reify,
        {
            TNat::to_usize::<RowWidth<S>>()
        }/*]*/

        /*[4*/pub fn column<Ix: TFin::Value<N = S::N>>(
            &self,
        ) -> &[CellOf<ColLens::Spec<S, Eval<Focus<S, Ix>>>>]
        where
            /*[2*/Focus<S, Ix>: ColLens::Value<S, Columns = SchemaCols<S>>,
            ColLens::Spec<S, Eval<Focus<S, Ix>>>: ColSpec::Value,/*]*/
        {
            <Eval<Focus<S, Ix>> as ColLens::Value<S>>::get(&self.cols)
                .as_inner()
                .as_slice()
        }/*]*/

        pub fn column_view<Ix: TFin::Value<N = S::N>>(
            &self,
        ) -> &dyn ColumnView::AsDynTrait
        where
            /*[2*/Focus<S, Ix>: ColLens::Value<S, Columns = SchemaCols<S>>,
            ColLens::Spec<S, Eval<Focus<S, Ix>>>: ColSpec::Value,/*]*/
        {
            <Eval<Focus<S, Ix>> as ColLens::Value<S>>::get(&self.cols)
        }
    }
}
```

```rust,pane-rust
let mut table = TableRegistry::<FourColumnSchema>::new();
/*[3*/assert_eq!(table.col_count(), 4);
assert_eq!(table.row_byte_width(), 29);
assert_eq!(table.nullable_count(), 1);/*]*/

table.insert_row(row![1_i64, None, String::from("ada"), true]);
table.insert_row(row![2_i64, Some(9.5_f32), String::from("grace"), false]);

// Exact typed slices via `Focus` (no casts or Option):
/*[4*/let ids: &[i64] = table.column::<TFin::lit!(0 below 4)>();
let scores: &[Option<f32>] = table.column::<TFin::lit!(1 below 4)>();
assert_eq!(ids, &[1, 2]);
assert_eq!(scores, &[None, Some(9.5)]);/*]*/

// Erased `&dyn ColumnView::AsDynTrait` view via the same lens:
let score = table.column_view::<TFin::lit!(1 below 4)>();
assert_eq!(score.format_cell(0), Some(String::from("NULL")));
assert_eq!(table.column_name::<TFin::lit!(2 below 4)>(), "name");
```

</div>

The schema measures read compile-time `TNat` terms back into runtime `usize` through the `Reify` idiom (`col_count` is `TNat::to_usize::<S::N>()` under the bound `Eval<S::N>: TNat::Reify`).

### Schema Violations Rejected at Compile Time

All six are `compile_fail` doctests in `lib.rs`:

```rust,does_not_compile
// 1. Out-of-bounds index on a three-column table (`TFin<N = 4>` vs `S::N = 3`):
let table = TableRegistry::<ThreeColumnSchema>::new();
let _ = table.column::<TFin::lit!(3 below 4)>(); // E0277

// 2. Wrong arity: a row's length is part of its type:
let mut table = TableRegistry::<FourColumnSchema>::new();
table.insert_row(row![1_i64]); // E0308

// 3. Wrong cell type (`String` where column 0 requires `i64`):
table.insert_row(row![String::from("bad"), None, String::from("a"), true]); // E0308

// 4. `None` in a non-nullable column (nullability is part of the cell type):
table.insert_row(row![None, None, String::from("a"), true]); // E0308

// 5. Two registries with different schemas are not interchangeable:
fn expect_four_columns(_: &TableRegistry<FourColumnSchema>) {}
let table = TableRegistry::<IdOnlySchema>::new();
expect_four_columns(&table); // E0308

// 6. A concrete column must implement every required `ColSpec::Interface` item:
struct Incomplete;
impl ColSpec::Interface for Incomplete {
    const NAME: &'static str = "incomplete";
} // E0046: missing `type Repr`
```
