# Dependent Records (`zstruct`)

A `zstruct` declares a dependent record (analogous to Lean 4's `structure`) that can hold **type-level fields** (`type`), **compile-time constants** (`const`), and **runtime functions or `&self`/`&mut self`/`self` methods** (`fn`), with optional default implementations.

---

## Defining a `zstruct`

```rust
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    /// Pure type-level dependent pair (Sigma type: `Items` depends on `Self::Len`).
    zstruct DynVec<T: Type> {
        type Len: TNat::AsTrait;
        type Items: TVec::AsTrait<T, N = Self::Len>;
    }

    /// Hybrid type-level + runtime record.
    zstruct ColSpec {
        /// Type-level fields (projected via `ColSpec::Kind<C>`, `ColSpec::Nullable<C>`).
        type Kind: ColKind::AsTrait;
        type Nullable: TBool::AsTrait;

        /// Runtime associated constant & methods.
        const NAME: &'static str;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;

        /// Default method inherited by every witness unless overridden.
        fn is_empty(&self) -> bool {
            self.row_count() == 0
        }
    }
}
```

Notice that `zstruct` takes uniform `<'a..., Params...>` parameters (including lifetimes and optional Rust trait bounds) plus optional trailing `where` clauses — following Lean 4's discipline, varying `: <Indices...> -> Type` indices belong exclusively to `zenum`.

---

## What `zstruct Dom<Params...>` Exports

Inside `pub mod Dom`, `du_t3::program!` emits:
- **`Dom::AsType<Params...>`** — reflected type former (`impl Type`).
- **`Dom::Interface<Params...>`** — open trait you implement on any concrete Rust witness struct `I` (stateful or zero-sized).
- **`Dom::Data<Params..., I>(pub I)`** — sealed wrapper newtype implementing `Dom::AsTrait<Params...>`, with `Data::new(inner)`, `Data::into_inner(self)`, `as_inner`, `as_inner_mut`, `Deref`, and `DerefMut`.
- **`Dom::AsTrait<Params...>`** — sealed point judgement carrying `Gate + TypeCheck<AsType<...>> + HasElim + Eval` plus all declared `type` / `const` / `fn` items.
- **`Dom::AsDynTrait<Params...>`** — automatically emitted object-safe trait collecting every dyn-compatible method on `Dom`, with a blanket `impl<..., T: AsTrait<...>> AsDynTrait<...> for T` (see [`runtime-and-dyn.md`](runtime-and-dyn.md)).
- **Projection aliases**: for every `type Field: Bound;`, `Dom::Field<C>` projects `<C as Dom::AsTrait<...>>::Field`.

---

## Constructing `zstruct` Values

You can construct a `zstruct` point in **two ways**:

### 1. Inline Struct Literals Inside `du_t3::program!`

Inside any `zfn` body, match arm, `let` binding, or call argument, write `Dom::AsTrait<...> { ... }`:

```rust
du_t3::program! {
    zenum Mode { Fast, Safe }

    zstruct Config {
        type Tag: Mode::AsTrait;
        const MAX_RETRIES: usize;
    }

    zfn DefaultConfig<M: Mode::AsTrait>: Config::AsTrait {
        Config::AsTrait {
            type Tag = M;
            const MAX_RETRIES: usize = 3;
        }
    }

    zfn ConfigMode<C: Config::AsTrait>: Mode::AsTrait {
        Config::Tag<C>
    }
}
```

Omitting any required non-defaulted item fails in `rustc` (`E0046`) and is preempted cleanly by `cargo-du-t3` (`incomplete_struct_literal`). Type-level fields in inline struct literals may also contain named typed holes (`type Tag = ?tag;`).

### 2. Concrete Rust Witnesses via `Dom::Interface` + `Dom::Data`

For stateful runtime values (buffers, connections, storage columns), implement `Dom::Interface` on an ordinary Rust `struct` and wrap it in `Dom::Data::new(val)`:

```rust
pub struct IntCol {
    rows: Vec<i64>,
}

impl ColSpec::Interface for IntCol {
    type Kind = ColKind::Int;
    type Nullable = TBool::False;
    const NAME: &'static str = "id";

    fn row_count(&self) -> usize {
        self.rows.len()
    }

    fn format_cell(&self, row: usize) -> Option<String> {
        self.rows.get(row).map(ToString::to_string)
    }
}

let col: ColSpec::Data<IntCol> = ColSpec::Data::new(IntCol { rows: vec![1, 2, 3] });
assert_eq!(col.row_count(), 3);
assert!(!col.is_empty()); // inherited default method
```

---

## Matching & Refining on a `zstruct`

Just like `zenum`, a `zstruct` has a uniform eliminator (`Data<..., I>`), and you can project its `type` fields in `match` scrutinees or bind them in `AsTrait` bounds:

```rust
zfn TagBoxId<T: Type, B: TagBox::AsTrait<T>>: TagBox::AsTrait<T, Tag = B::Tag> {
    match B as TagBox::AsTrait<T, Tag = B::Tag> {
        TagBox::Data<T, I: TagBox::Interface<T>> => TagBox::Data<T, I>,
    }
}
```

For pure field access, `Dom::Field<C>` (e.g., `Config::Tag<C>`) is usually even more direct.

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Missing a Required Item in an Inline Struct Literal

Suppose `Config` declares `type Tag: Mode::AsTrait;`, `const MAX_RETRIES: usize;`, and `fn label() -> &'static str;` (all without defaults). Omitting `MAX_RETRIES`:

```rust
/// Does NOT compile: `MAX_RETRIES` is missing.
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

error: aborting due to 1 previous error
```

### Mistake 2 — Wrong `type` Field Bound

Assigning a `TNat` where a `Mode::AsTrait` field is expected:

```rust
/// Does NOT compile: `TNat::Zero` does not satisfy `Mode::AsTrait`.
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

### Mistake 3 — Defaulted vs. Required `fn` Items

Items declared *with* a default body on `zstruct` (like `fn is_empty(&self) -> bool { self.row_count() == 0 }`) may be omitted in both `impl Dom::Interface` and inline literals; items declared *without* a default body (like `fn bump(&mut self, by: usize) -> usize;`) are always enforced (`E0046: missing: bump` if omitted).
