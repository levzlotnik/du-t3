# Dependent Records (`zstruct`)

A **`zstruct`** declares a dependent record (analogous to Lean 4's `structure`) combining **type-level fields** (`type` — including unbounded Rust types and GATs), **compile-time constants** (`const` — with optional defaults), and **runtime functions or methods** (`fn` — with optional default bodies).

Idiomatic `du-t3` code uses `zstruct` in place of plain hand-written Rust `trait`s whenever an interface interacts with DTT domains or needs runtime witnesses / object-safe `dyn` dispatch.

---

## 1. Defining a `zstruct`

`zstruct` supports full Rust associated-type / GAT syntax, optional bounds, default `const` values, and required or defaulted `fn` methods:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    /// Pure type-level dependent pair (Sigma type: `Items` depends on `Self::Len`).
    zstruct DynVec<T: Type> {
        type Len: TNat::AsTrait;
        type Items: TVec::AsTrait<T, N = Self::Len>;
    }

    /// Hybrid DTT + runtime record (from `examples/registry/src/kind.rs`).
    zstruct ColRepr {
        /// DTT-bounded associated types (projected via `ColRepr::Kind<R>`, `ColRepr::Nullable<R>`).
        type Kind: ColKind::AsTrait;
        type Nullable: TBool::AsTrait;

        /// Unbounded ordinary Rust type — no `: Bound` required!
        type CellTy;

        /// Compile-time constants (required or with a default value).
        const KIND_TAG: &'static str;
        const IS_NULLABLE: bool;
        const FORMAT_VERSION: u32 = 1;

        /// Receiverless runtime function operating on `Self::CellTy`.
        fn format_value(cell: &Self::CellTy) -> String;
    }

    /// Generic associated type (GAT) inside a `zstruct`.
    zstruct Functor {
        type Obj<X>;
        fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Self::Obj<X>, f: F) -> Self::Obj<Y>;
    }

    /// Stateful runtime view with default methods and automatic `AsDynTrait`.
    zstruct ColumnView {
        fn col_name(&self) -> &'static str;
        fn kind_tag(&self) -> &'static str;
        fn is_nullable(&self) -> bool;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;

        /// Default method inherited by every witness unless overridden.
        fn is_empty(&self) -> bool {
            self.row_count() == 0
        }
    }
}
```

> **Parameters vs. indices:** `zstruct` takes uniform `<'a..., Params...>` parameters (including lifetimes and optional Rust trait bounds) plus optional trailing `where` clauses. Following Lean 4's discipline, varying `: <Indices...> -> Type` indices belong exclusively to `zenum`.

---

## 2. What `zstruct Dom<Params...>` Exports

Inside `pub mod Dom`, `du_t3::program!` emits:
- **`Dom::AsType<Params...>`** — reflected type former (`impl Type`).
- **`Dom::Interface<Params...>`** — open trait you implement on any concrete Rust witness struct `I` (stateful or zero-sized).
- **`Dom::Data<Params..., I>(pub I)`** — sealed transparent wrapper newtype implementing `Dom::AsTrait<Params...>`, with `Data::new(inner)`, `Data::into_inner(self)`, `as_inner`, `as_inner_mut`, `Deref`, and `DerefMut`.
- **`Dom::AsTrait<Params...>`** — sealed point judgement carrying `Dtt::AsTrait + Gate + TypeCheck<AsType<...>> + HasElim + Eval` plus every declared `type` / `const` / `fn` item.
- **`Dom::AsDynTrait<Params...>`** — automatically emitted object-safe trait collecting every dyn-compatible `&self` / `&mut self` method on `Dom`, with a blanket `impl<..., T: AsTrait<...>> AsDynTrait<...> for T` (see [Runtime Interop & `AsDynTrait`](runtime-and-dyn.md)).
- **Top-level field projection aliases**: for every non-GAT `type Field`, `Dom::Field<Params..., C>` projects `<C as Dom::AsTrait<Params...>>::Field` (for instance `ColSpec::Repr<Head>` or `ColLens::Spec<S, L>`).

---

## 3. Constructing `zstruct` Values

You can construct a `zstruct` point in **two ways**:

### A. Inline Struct Literals Inside `du_t3::program!`

Inside any `zfn` body, match arm, `let` binding, or call argument, write `Dom::AsTrait<Args...> { ... }`:

```rust,compiles
du_t3::program! {
    zstruct NullableType {
        type Ty;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::Ty) -> String;
    }

    /// Wraps `T` as `Option<T>` when `Nullable == True`, else `T`.
    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::AsTrait>: NullableType::AsTrait {
        match Nullable {
            TBool::True => NullableType::AsTrait {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(v) => v.to_string(),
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
}
```

Omitting any required (non-defaulted) item fails in `rustc` (`E0046`) and is preempted cleanly by `cargo-du-t3` (`incomplete_struct_literal`). Type-level fields in inline literals may also contain named typed holes (`type Tag = ?tag;`).

### B. Concrete Rust Witnesses via `Dom::Interface` + `Dom::Data`

For stateful runtime values (buffers, column storage, lens witnesses, connections), implement `Dom::Interface` on an ordinary Rust `struct` and wrap it in `Dom::Data::new(val)`:

```rust,compiles
pub struct IdCol;

impl ColSpec::Interface for IdCol {
    type Repr = ColKind::Repr::Call<ColKind::Int, TBool::False>;
    const NAME: &'static str = "id";
}

/// Sealed `ColSpec::AsTrait` point usable inside `TVec<ColSpec::AsType>`:
type IdSpec = ColSpec::Data<IdCol>;
```

Or with runtime state (from `examples/registry/src/column.rs`):

```rust,compiles
pub struct ColumnBuf<C: ColSpec::AsTrait> {
    cells: Vec<CellOf<C>>,
}

impl<C: ColSpec::AsTrait> ColumnView::Interface for ColumnBuf<C> {
    fn col_name(&self) -> &'static str { C::NAME }
    fn kind_tag(&self) -> &'static str { <C::Repr as ColRepr::AsTrait>::KIND_TAG }
    fn is_nullable(&self) -> bool { <C::Repr as ColRepr::AsTrait>::IS_NULLABLE }
    fn row_count(&self) -> usize { self.cells.len() }
    fn format_cell(&self, row: usize) -> Option<String> {
        self.cells.get(row).map(<C::Repr as ColRepr::AsTrait>::format_value)
    }
}

let col: ColumnView::Data<ColumnBuf<IdSpec>> = ColumnView::Data::new(ColumnBuf::new());
let erased: &dyn ColumnView::AsDynTrait = &col;
```

---

## 4. Matching & Projecting `zstruct` Fields

For reading type fields, top-level projection aliases (`ColSpec::Repr<C>`, `TensorLayout::Shape<N, L>`) are concise and direct. You can also eliminate a `zstruct` with `match` when refining fields via ATBs:

```rust,compiles
zfn TagBoxId<T: Type, B: TagBox::AsTrait<T>>: TagBox::AsTrait<T, Tag = B::Tag> {
    match B as TagBox::AsTrait<T, Tag = B::Tag> {
        TagBox::Data<T, I: TagBox::Interface<T>> => TagBox::Data<T, I>,
    }
}
```

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Missing a Required Item in an Inline Struct Literal

```rust,does_not_compile
zfn IncompleteConfig<M: Mode::AsTrait>: Config::AsTrait {
    Config::AsTrait {
        type Tag = M;
        fn label() -> &'static str { "broken" }
    }
}
```

`cargo du-t3 check` flags the exact missing item (plain `rustc` reports `E0046: missing: MAX_RETRIES`):

```text
error: [dtt] incomplete `Config` literal in `IncompleteConfig`: missing `const MAX_RETRIES`
  --> src/lib.rs:11:9
   |
11 |         Config::AsTrait {
   |         ^^^^^^^^^^^^^^^
   |
   = help: provide all items declared by `zstruct Config`: `const MAX_RETRIES`
```

### Mistake 2 — Wrong `type` Field Bound

```rust,does_not_compile
zfn WrongField<U: Unit::AsTrait>: Config::AsTrait {
    Config::AsTrait {
        type Tag = TNat::Zero;
        const MAX_RETRIES: usize = 3;
        fn label() -> &'static str { "bad" }
    }
}
```

- Under **`cargo du-t3 check`**: reports `struct_field_type_mismatch` pointing directly at `type Tag = TNat::Zero;` (`expected Mode::AsTrait, found TNat::AsType`).
- Under **plain `rustc`**: fails with **`E0277`** / **`E0271`** on `Config::Interface::Tag`.

### Mistake 3 — Defaulted vs. Required Items

Items declared *with* a default (`const FORMAT_VERSION: u32 = 1;` or `fn is_empty(&self) -> bool { self.row_count() == 0 }`) may be omitted in both `impl Dom::Interface` and inline literals; items without defaults are always enforced (`E0046` if omitted).
