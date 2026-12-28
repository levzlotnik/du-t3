# Dependent Records (`zstruct`)

A **`zstruct`** declares a dependent record (analogous to Lean 4's `structure`) combining **type-level fields** (`type`, including unbounded Rust types and GATs), **compile-time constants** (`const`, with optional defaults), and **runtime functions or methods** (`fn`, with optional default bodies).

Reach for `zstruct` instead of a plain hand-written Rust `trait` whenever an interface carries type-level fields, interacts with `zfn`s, or needs runtime witnesses and object-safe `dyn` dispatch.

---

## 1. Defining a `zstruct`

`zstruct` supports full Rust associated-type / GAT syntax, optional bounds, default `const` values, and required or defaulted `fn` methods:

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

du_t3::program! {
    /// Length-tagged vector record (Sigma type: `Items` is a `TVec` of exact
    /// length `N`, referencing the record's own parameter, just like
    /// `TensorLayout::Shape` in `examples/tensor`).
    zstruct SizedVec<T: Type, N: TNat::Value> {
        type Items: TVec::Value<T, N = N>;
    }

    zenum ColKind { Int, Float, Text, Flag }

    /// Hybrid DTT + runtime record (from `examples/registry/src/kind.rs`).
    zstruct ColRepr {
        /// DTT-bounded associated types (projected via `ColRepr::Kind<R>`, `ColRepr::Nullable<R>`).
        type Kind: ColKind::Value;
        type Nullable: TBool::Value;

        /// Unbounded ordinary Rust type (no `: Bound` required).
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

struct TwoNats;
impl SizedVec::Interface<TNat::AsType, TNat::lit!(2)> for TwoNats {
    type Items = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)];
}

struct VecFunctor;
impl Functor::Interface for VecFunctor {
    type Obj<X> = Vec<X>;
    fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Vec<X>, f: F) -> Vec<Y> {
        fx.iter().map(f).collect()
    }
}

#[test]
fn sized_vec_and_functor_implementations_work() {
    use Functor::Value as _;

    type S = SizedVec::Data<TNat::AsType, TNat::lit!(2), TwoNats>;
    assert_defeq::<
        SizedVec::Items<TNat::AsType, TNat::lit!(2), S>,
        TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2)],
    >();

    type VF = Functor::Data<VecFunctor>;
    let nums: Functor::Obj<VF, i32> = vec![1, 2, 3];
    assert_eq!(VF::fmap(nums, |n| n * 2), vec![2, 4, 6]);
}
```

> **Parameters vs. indices:** `zstruct` takes uniform `<'a..., Params...>` parameters (including lifetimes and optional Rust trait bounds) plus optional trailing `where` clauses. Following Lean 4's discipline, varying `: <Indices...> -> Type` indices belong exclusively to `zenum`.

---

## 2. What `zstruct Dom<Params...>` Exports

Inside `pub mod Dom`, `du_t3::program!` generates:
- **`Dom::AsType<Params...>`**: the type-level name passed to `: Type` parameters (for example `TVec::Value<ColSpec::AsType>`).
- **`Dom::Interface<Params...>`**: the open trait you implement on any concrete Rust struct `I` (stateful or zero-sized).
- **`Dom::Data<Params..., I>(pub I)`**: a transparent wrapper newtype turning `I: Dom::Interface<Params...>` into a `Dom::Value<Params...>`, with `Data::new(inner)`, `Data::into_inner(self)`, `as_inner`, `as_inner_mut`, `Deref`, and `DerefMut`.
- **`Dom::Value<Params...>`**: the sealed trait bound you write on `zfn` parameters, fields, and return types (use `Dom::Expr<Params...>` only when calling a `zfn` returning `Dom` from plain Rust outside `du_t3::program!`).
- **`Dom::AsDynTrait<Params...>`**: an automatically generated object-safe trait collecting every dyn-compatible `&self` / `&mut self` method on `Dom`, with a blanket impl for every `Dom::Value<Params...>` (see [Runtime Interop & `AsDynTrait`](runtime-and-dyn.md)).
- **Top-level field projection aliases**: for every non-GAT `type Field`, `Dom::Field<Params..., C>` projects `<C as Dom::Value<Params...>>::Field` (for instance `ColSpec::Repr<Head>` or `NullableType::Ty<NullTy>`). Constants and functions are accessed directly through `Dom::Value`: `<C as Dom::Value<...>>::KIND_TAG`.

*(For the full generated trait ABI behind `Interface`, `Data`, and `Value`, see [Part V — Macro & Builtins Compiler](../05-internals/macro-compiler.md).)*

---

## 3. Constructing `zstruct` Values

You can construct a `zstruct` value in **two ways**:

### A. Inline Struct Literals Inside `du_t3::program!`

Inside any `zfn` body, match arm, `let` binding, or call argument, write `Dom::Value<Args...> { ... }`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    zstruct NullableType {
        type Ty;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::Ty) -> String;
    }

    /// Wraps `T` as `Option<T>` when `Nullable == True`, else `T`.
    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::Value>: NullableType::Value {
        match Nullable {
            TBool::True => NullableType::Value {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(v) => v.to_string(),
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
}

#[test]
fn wrap_type_projects_and_formats() {
    // Outside `du_t3::program!`, wrap the `zfn` call in `Eval<...>` before
    // projecting a `zstruct` field (`let` bindings inside `program!` already hold `Value`s).
    type OptI64 = WrapType<i64, TBool::True>;
    let cell: NullableType::Ty<Eval<OptI64>> = Some(42);
    assert_eq!(<OptI64 as NullableType::Expr>::format_value(&cell), "42");
    assert_eq!(<OptI64 as NullableType::Expr>::format_value(&None), "NULL");
}
```

Omitting any required (non-defaulted) item fails in `rustc` (`E0046`) and produces a clear diagnostic in `cargo-du-t3`. Type-level fields in inline literals may also contain named typed holes (`type Tag = ?tag;`).

### B. Concrete Rust Witnesses via `Dom::Interface` + `Dom::Data`

For stateful runtime values (buffers, column storage, lens witnesses, connections), implement `Dom::Interface` on an ordinary Rust `struct` and wrap it in `Dom::Data::new(val)`:

```rust
pub struct IdCol;

impl ColSpec::Interface for IdCol {
    type Repr = ColKind::Repr<ColKind::Int, TBool::False>;
    const NAME: &'static str = "id";
}

/// Sealed `ColSpec::Value` point usable inside `TVec<ColSpec::AsType>`:
type IdSpec = ColSpec::Data<IdCol>;
```

Or with runtime state (from `examples/registry/src/column.rs`):

```rust
pub struct ColumnBuf<C: ColSpec::Value> {
    cells: Vec<CellOf<C>>,
}

impl<C: ColSpec::Value> ColumnView::Interface for ColumnBuf<C> {
    fn col_name(&self) -> &'static str { <C as ColSpec::Value>::NAME }
    fn kind_tag(&self) -> &'static str { <ColSpec::Repr<C> as ColRepr::Value>::KIND_TAG }
    fn is_nullable(&self) -> bool { <ColSpec::Repr<C> as ColRepr::Value>::IS_NULLABLE }
    fn row_count(&self) -> usize { self.cells.len() }
    fn format_cell(&self, row: usize) -> Option<String> {
        self.cells.get(row).map(<ColSpec::Repr<C> as ColRepr::Value>::format_value)
    }
}

let col: ColumnView::Data<ColumnBuf<IdSpec>> = ColumnView::Data::new(ColumnBuf::new());
let erased: &dyn ColumnView::AsDynTrait = &col;
```

---

## 4. Matching & Projecting `zstruct` Fields

For reading type fields, top-level projection aliases (`ColSpec::Repr<C>`, `TensorLayout::Shape<N, L>`) are concise and direct. You can also eliminate a `zstruct` with `match` on its `Data` carrier, refining the matched witness through its `Interface` bound (this is the real `Pair::SwapMatch` from `crates/du-t3-corpus/src/domains.rs`):

```rust,compiles
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Polymorphic dependent pair record.
    zstruct Pair<T1: Type, T2: Type> {
        type Fst: OfType<T1>;
        type Snd: OfType<T2>;
    }

    /// Operations attached to `Pair<A, B>`.
    impl<A: Type, B: Type> zstruct Pair<A, B> {
        /// Swap the receiver by matching on its data carrier.
        zfn SwapMatch<Self>: Pair::Value<B, A> {
            match Self as Pair::Value<A, B> {
                Pair::Data<A, B, I: Pair::Interface<A, B>> => Pair::Value<B, A> {
                    type Fst = <I as Pair::Interface<A, B>>::Snd;
                    type Snd = <I as Pair::Interface<A, B>>::Fst;
                },
            }
        }
    }

    zfn MakePair<N: TNat::Value, B: TBool::Value>: Pair::Value<TNat::AsType, TBool::AsType> {
        Pair::Value<TNat::AsType, TBool::AsType> {
            type Fst = N;
            type Snd = B;
        }
    }
}

#[test]
fn pair_swap_match_evaluates() {
    type P = MakePair<TNat::lit!(3), TBool::True>;
    type Swapped = Pair::SwapMatch<TNat::AsType, TBool::AsType, P>;
    assert_defeq::<Pair::Fst<TBool::AsType, TNat::AsType, Swapped>, TBool::True>();
    assert_defeq::<Pair::Snd<TBool::AsType, TNat::AsType, Swapped>, TNat::lit!(3)>();
}
```

The arm pattern `Pair::Data<A, B, I: Pair::Interface<A, B>>` binds the matched witness `I`. Its fields are then projected through fully-qualified `<I as Pair::Interface<A, B>>::...` paths (or, inside `impl zstruct Dom`, via `Self::Field` on the receiver).

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Missing a Required Item in an Inline Struct Literal

```rust,does_not_compile
zfn IncompleteConfig<M: Mode::Value>: Config::Value {
    Config::Value {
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
11 |         Config::Value {
   |         ^^^^^^^^^^^^^^^
   |
   = help: provide all items declared by `zstruct Config`: `const MAX_RETRIES`
```

### Mistake 2 — Wrong `type` Field Bound

```rust,does_not_compile
zfn WrongField<U: Unit::Value>: Config::Value {
    Config::Value {
        type Tag = TNat::Zero;
        const MAX_RETRIES: usize = 3;
        fn label() -> &'static str { "bad" }
    }
}
```

- Under **`cargo du-t3 check`**: reports `struct_field_type_mismatch` pointing directly at `type Tag = TNat::Zero;` (`expected Mode::Value, found TNat::AsType`).
- Under **plain `rustc`**: fails with **`E0277`** / **`E0271`** on `Config::Interface::Tag`.

### Mistake 3 — Defaulted vs. Required Items

Items declared *with* a default (`const FORMAT_VERSION: u32 = 1;` or `fn is_empty(&self) -> bool { self.row_count() == 0 }`) may be omitted in both `impl Dom::Interface` and inline literals; items without defaults are always enforced (`E0046` if omitted).
