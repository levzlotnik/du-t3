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

<div class="dtt-flow" data-preset="interop"
  data-titles="program! (WrapType literal)|Outside: projecting via Eval / Expr"
  data-legend="1:zstruct carrier|2:Inline literal|3:Eval<..> for type proj|4:Expr for fn call">

```rust,pane-surface
du_t3::program! {
    /*[1*/zstruct NullableType {
        type Ty;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::Ty) -> String;
    }/*]*/

    zfn WrapType<
        T: ::core::fmt::Display,
        Nullable: TBool::Value,
    >: NullableType::Value {
        match Nullable {
            /*[2*/TBool::True => NullableType::Value {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    cell.as_ref().map_or("NULL".into(), ToString::to_string)
                }
            },/*]*/
            /*[2*/TBool::False => NullableType::Value {
                type Ty = T;
                const IS_NULLABLE: bool = false;
                fn format_value(cell: &T) -> String { cell.to_string() }
            },/*]*/
        }
    }
}
```

```rust,pane-rust
// Outside `program!`, normalize `zfn` calls with `Eval<..>`
// before projecting a `zstruct` type field:
type OptI64 = WrapType<i64, TBool::True>;

/*[3*/let cell: NullableType::Ty<Eval<OptI64>> = Some(42);/*]*/

// Call associated `fn`s through `Dom::Expr`:
/*[4*/assert_eq!(
    <OptI64 as NullableType::Expr>::format_value(&cell),
    "42",
);
assert_eq!(
    <OptI64 as NullableType::Expr>::format_value(&None),
    "NULL",
);/*]*/
```

</div>

Omitting any required (non-defaulted) item fails in `rustc` (`E0046`) and produces a clear diagnostic in `cargo-du-t3`. Type-level fields in inline literals may also contain named typed holes (`type Tag = ?tag;`).

### B. Concrete Rust Witnesses via `Dom::Interface` + `Dom::Data`

For stateful runtime values (buffers, column storage, lens witnesses, connections), implement `Dom::Interface` on an ordinary Rust `struct` and wrap it in `Dom::Data::new(val)`:

<div class="dtt-flow" data-preset="record"
  data-titles="zstruct declaration|impl Interface|Usage: Data & AsDynTrait"
  data-legend="1:ColSpec metadata|2:ColumnView methods|3:State in ColumnBuf|4:dyn dispatch">

```rust,pane-surface
du_t3::program! {
    /*[1*/zstruct ColSpec {
        type Repr: ColRepr::Value;
        const NAME: &'static str;
    }/*]*/

    /*[2*/zstruct ColumnView {
        fn col_name(&self) -> &'static str;
        fn kind_tag(&self) -> &'static str;
        fn is_nullable(&self) -> bool;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;
    }/*]*/
}
```

```rust,pane-rust
/*[1*/pub struct IdCol;
impl ColSpec::Interface for IdCol {
    type Repr = ColKind::Repr<ColKind::Int, TBool::False>;
    const NAME: &'static str = "id";
}/*]*/

/*[3*/pub struct ColumnBuf<C: ColSpec::Value> {
    cells: Vec<CellOf<C>>,
}/*]*/

/*[2*/impl<C: ColSpec::Value> ColumnView::Interface for ColumnBuf<C> {
    fn col_name(&self) -> &'static str {
        <C as ColSpec::Value>::NAME
    }
    fn kind_tag(&self) -> &'static str {
        <ColSpec::Repr<C> as ColRepr::Value>::KIND_TAG
    }
    fn is_nullable(&self) -> bool {
        <ColSpec::Repr<C> as ColRepr::Value>::IS_NULLABLE
    }
    fn row_count(&self) -> usize { self.cells.len() }
    fn format_cell(&self, row: usize) -> Option<String> {
        self.cells.get(row)
            .map(<ColSpec::Repr<C> as ColRepr::Value>::format_value)
    }
}/*]*/
```

```rust,pane-rust
// Sealed `ColSpec::Value` point usable inside `TVec<ColSpec::AsType>`:
/*[1*/type IdSpec = ColSpec::Data<IdCol>;/*]*/

// Wrap runtime state in `ColumnView::Data`:
/*[3*/let col: ColumnView::Data<ColumnBuf<IdSpec>> =
    ColumnView::Data::new(ColumnBuf::new());/*]*/

// Coerce directly to the auto-generated object-safe trait:
/*[4*/let erased: &dyn ColumnView::AsDynTrait = &col;/*]*/
```

</div>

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

Plain `rustc` reports `E0046: missing: MAX_RETRIES`; `cargo du-t3 check` flags the exact missing item.

<div class="dtt-flow" data-preset="why" data-titles="Broken / Fixed|cargo du-t3 / cargo check" data-legend="1:Function name|2:Inline literal|3:Missing const MAX_RETRIES">

```rust,pane-surface
zfn /*[1*/IncompleteConfig/*]*/<M: Mode::Value>: Config::Value {
    /*[2*/Config::Value {
        type Tag = M;
        fn label() -> &'static str { "broken" }
    }/*]*/
}
```

```rust,pane-surface,alt
zfn /*[1*/IncompleteConfig/*]*/<M: Mode::Value>: Config::Value {
    /*[2*/Config::Value {
        type Tag = M;
        /*[3*/const MAX_RETRIES: usize = 3;/*]*/
        fn label() -> &'static str { "fixed" }
    }/*]*/
}
```

```text,pane-dtt
error: [dtt] incomplete `Config` literal in `/*[1*/IncompleteConfig/*]*/`: missing `/*[3*/const MAX_RETRIES/*]*/`
  --> src/lib.rs:13:9
   |
13 |         /*[2*/Config::Value {/*]*/
   |         ^^^^^^
   |
   = help: provide all items declared by `zstruct Config`: `/*[3*/const MAX_RETRIES/*]*/`

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error[E0046]: not all trait items implemented, missing: `/*[3*/MAX_RETRIES/*]*/`
  --> src/lib.rs:13:9
   |
 8 |         /*[3*/const MAX_RETRIES: usize;/*]*/
   |               ----------- `MAX_RETRIES` from trait
...
13 |         /*[2*/Config::Value {/*]*/
   |         ^^^^^^ missing `/*[3*/MAX_RETRIES/*]*/` in implementation

For more information about this error, try `rustc --explain E0046`.
error: could not compile `zstruct_m1` (lib) due to 1 previous error
```

</div>

### Mistake 2 — Wrong `type` Field Bound

<div class="dtt-flow" data-preset="why" data-titles="Code|cargo du-t3 / cargo check" data-legend="1:Wrong field type|2:Expected Mode::Value">

```rust,pane-surface
zfn WrongField<U: Unit::Value>: Config::Value {
    Config::Value {
        /*[1*/type Tag = TNat::Zero;/*]*/
        const MAX_RETRIES: usize = 3;
        fn label() -> &'static str { "bad" }
    }
}
```

```text,pane-dtt
error: [dtt] field `/*[1*/Tag/*]*/` of `Config` in `WrongField` expects `/*[2*/Mode::Value/*]*/`, found `/*[1*/TNat::Zero/*]*/` (`/*[1*/TNat::AsType/*]*/`)
  --> src/lib.rs:12:18
   |
12 |         /*[1*/type Tag = TNat::Zero;/*]*/
   |                  ^^^

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error[E0277] / error[E0271] on Config::Interface::Tag
```

</div>

### Mistake 3 — Defaulted vs. Required Items

Defaulted items (`FORMAT_VERSION`, `is_empty`) may be omitted in both `impl Dom::Interface` and inline literals; required items without defaults are enforced with `E0046`.

<div class="dtt-flow" data-preset="why" data-titles="Broken / Fixed|cargo du-t3 / cargo check" data-legend="1:May be omitted|2:Always enforced">

```rust,pane-surface
zstruct ColumnView {
    /*[2*/const KIND_TAG: &'static str;/*]*/
    /*[1*/const FORMAT_VERSION: u32 = 1;/*]*/
    /*[2*/fn row_count(&self) -> usize;/*]*/
    /*[1*/fn is_empty(&self) -> bool { self.row_count() == 0 }/*]*/
}

pub struct BadCol;
impl ColumnView::Interface for BadCol {}
```

```rust,pane-surface,alt
pub struct GoodCol;
impl ColumnView::Interface for GoodCol {
    /*[2*/const KIND_TAG: &'static str = "Int";/*]*/
    /*[2*/fn row_count(&self) -> usize { 0 }/*]*/
    /*[1*/ // FORMAT_VERSION and is_empty use their defaults /*]*/
}
```

```text,pane-dtt
error[E0046]: not all trait items implemented, missing: `/*[2*/KIND_TAG/*]*/`, `/*[2*/row_count/*]*/`
  --> src/lib.rs:15:1
   |
 5 |         /*[2*/const KIND_TAG: &'static str;/*]*/
   |               -------- `KIND_TAG` from trait
 6 |         /*[1*/const FORMAT_VERSION: u32 = 1;/*]*/
 7 |         /*[2*/fn row_count(&self) -> usize;/*]*/
   |            --------- `row_count` from trait
...
15 | impl ColumnView::Interface for BadCol {}
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ missing `/*[2*/KIND_TAG/*]*/`, `/*[2*/row_count/*]*/` in implementation

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error[E0046]: not all trait items implemented, missing: `/*[2*/KIND_TAG/*]*/`, `/*[2*/row_count/*]*/`
  --> src/lib.rs:15:1
   |
 5 |         /*[2*/const KIND_TAG: &'static str;/*]*/
   |               -------- `KIND_TAG` from trait
 6 |         /*[1*/const FORMAT_VERSION: u32 = 1;/*]*/
 7 |         /*[2*/fn row_count(&self) -> usize;/*]*/
   |            --------- `row_count` from trait
...
15 | impl ColumnView::Interface for BadCol {}
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ missing `/*[2*/KIND_TAG/*]*/`, `/*[2*/row_count/*]*/` in implementation

For more information about this error, try `rustc --explain E0046`.
error: could not compile `zstruct_m3` (lib) due to 1 previous error
```

</div>
