---
name: du-t3
description: Write, verify, and interactively develop dependent-type-level Rust programs with `du-t3` (`du_t3::program!`), named `?name` typed holes, and `cargo du-t3` CLI / MCP tools.
---

# `du-t3` Userspace Handbook & Workflow

`du-t3` (**Dependent Uniform Type Theory in Traits**) lowers `du_t3::program!`
into pure Rust traits under an MLTT + Normalization-by-Evaluation (NbE) ABI so
`rustc`'s trait solver performs type checking, normalization, exhaustiveness,
closure sealing, and determinism checks, while `cargo-du-t3` adds proactive
diagnostics, Size-Change Termination (SCT), `IsDefEq` checks, and interactive
named typed holes (`?name`).

## Project Setup & Idioms

- Open files with `du_t3::setup!();` and place DTT definitions inside
  `du_t3::program! { ... }`. Never add crate-level `#![allow(...)]` attributes.
- Import standard domains with `use du_t3::std::*;` — every stdlib domain uses
  a `T*` prefix (`TBool`, `TNat`, `TFin`, `TVec`, `TList`, `TOption`, `TResult`,
  `TPair`, `TOrdering`, `TFn`), so it never shadows Rust's prelude `Vec`,
  `Option`, or `Result`.
- **Prefer `zstruct` over plain Rust `trait`s**: whenever you need an
  interface, type-level-to-runtime bridge, lens, or heterogeneous object-safe
  view over DTT domains, define a `zstruct` inside `du_t3::program!` rather
  than a hand-written Rust `trait`.
- Always check and test with **`cargo du-t3 check`** / **`cargo du-t3 test`**
  (in addition to plain `cargo test`) so `du-t3`'s proactive driver checks run.

---

## Complete Surface Syntax Reference

### 1. Inductive Types & Indexed GADTs (`zenum`)

- **Plain `zenum`**:
  ```rust
  zenum ColKind { Int, Float, Text, Flag }
  ```
- **Parameterized `zenum`**:
  ```rust
  zenum TList<T: Type> {
      Nil<T>,
      Cons<T, Head: OfType<T>, Tail: TList::Value<T>>,
  }
  ```
- **ATB-indexed GADT (`<Indices...> -> Type`)**:
  ```rust
  zenum TVec<T: Type>: <N: TNat::Value> -> Type {
      VNil<T> => TVec::Value<T, N = TNat::Zero>,
      VCons<T, Head: OfType<T>, Tail: TVec::Value<T, N = NPrev>>
          => TVec::Value<T, N = TNat::Succ<NPrev>>,
  }
  ```
  Fresh index identifiers like `NPrev` inside a field bound desugar
  automatically to `Tail::N`.
- **Stateful `zenum` constructors (named runtime fields)**:
  Any constructor (plain, parameterized, or indexed GADT) may carry named
  runtime fields in `{ field: Ty, ... }`:
  ```rust
  zenum Row: <S: TVec::Value<ColSpec::AsType>> -> Type {
      Empty => Row::Value<S = TVec::VNil<ColSpec::AsType>>,
      Cons<
          Head: ColSpec::Value,
          Tail: TVec::Value<ColSpec::AsType>,
          Rest: Row::Value<S = Tail>,
          Cell: Sized,
      > {
          value: Cell,
          rest: Rest,
      } => Row::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
  }
  ```
  - Emits `pub struct Cons<...> { pub value: ..., pub rest: ..., _dtt_phantom: ... }`
    and a plain **`pub fn new(value: ..., rest: ...) -> Self`** hiding
    `_dtt_phantom`.
  - Constructors without `{ ... }` remain ZST unit/tuple structs (`Row::Empty`).
- **Emitted domain paths**:
  - `Dom::AsType<Params..., Indices...>` — reflected type term (for `OfType<...>`)
  - `Dom::Value<Params..., Idx = Val>` — main surface value judgement (evaluated canonical normal form, mono-safe; carries index ATBs `Self::Idx`)
  - `Dom::Expr<Params...>` — normalizable expression judgement (handled automatically inside `du_t3::program!`, used in plain Rust outside `program!` when bounding an unevaluated `zfn` call)
  - `Dom::Term<Params...>` — lazy syntactic typing judgement (internal)
  - `Dom::intro::*` — constructors (also re-exported directly as `Dom::Ctor`)

### 2. Dependent Records (`zstruct`)

`zstruct` accepts full Rust associated-type / GAT syntax, optional bounds,
default `const`s, and runtime `fn` items (with optional default bodies):

```rust
zstruct ColRepr {
    type Kind: ColKind::Value;       // DTT-bounded associated type
    type Nullable: TBool::Value;
    type CellTy;                     // Unbounded Rust type (verbatim)
    const KIND_TAG: &'static str;    // Required const (or `= default;`)
    const VERSION: u32 = 1;          // Optional default const
    fn format_value(cell: &Self::CellTy) -> String; // Receiverless fn
}

zstruct GeneralFunctor {
    type Obj<X>;                     // GAT (unbounded or bounded + optional where)
    fn fmap<X, Y, F: Fn(&X) -> Y>(fx: Self::Obj<X>, f: F) -> Self::Obj<Y>;
}

zstruct ColumnView {
    fn col_name(&self) -> &'static str;
    fn row_count(&self) -> usize;
    fn summary(&self) -> String {    // Default body inherited by all impls
        format!("{} ({})", self.col_name(), self.row_count())
    }
}
```

- **Emitted items for `zstruct Dom<Params...>`**:
  - `Dom::Interface<Params...>` — implement this for your concrete Rust struct `MyImpl`.
  - `Dom::Data<Params..., MyImpl>` — newtype wrapper (`::new(inner)`, `.into_inner()`,
    `.as_inner()`, `.as_inner_mut()`) implementing `Dom::Value<Params...>`.
  - `Dom::Value<Params...>` (and `Dom::Expr<Params...>` for unevaluated `zfn` calls outside `program!`) — DTT judgement traits exposing every `type`, `const`, and `fn`.
  - `Dom::AsDynTrait<Params...>` — auto-emitted object-safe trait containing
    every dyn-compatible `&self` / `&mut self` non-generic method whose signature
    does not mention `Self` (blanket-implemented for all `T: Dom::Value`).
  - Top-level projections: `Dom::Field<Params..., D>` (and `Dom::Obj<Params..., D, X>`
    for GATs).
- **Lifetimes on `zstruct` `fn` items**: prefer **elided lifetimes**
  (`fn get(cols: &Cols) -> &ColumnBuf<Self::Col>;`) over explicit late-bound
  `<'a>` generics (explicit late-bound lifetimes fail turbofish forwarding
  with `E0794`). For callbacks, use `<F: FnMut(&dyn ColumnView::AsDynTrait)>`.

### 3. Functions (`zfn`), `use` / `extern` Imports, Domain Methods (`impl zenum|zstruct Dom`), & Regular Rust in `program!`

- **Top-level `zfn`** (DTT-bounded, Rust-trait-bounded, or unbounded params):
  ```rust
  zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::Value>: NullableType::Value {
      match Nullable { ... }
  }
  ```
- **Module-attached `impl zenum Dom { ... }` / `impl zstruct Dom { ... }`** (kind tag required):
  ```rust
  impl zenum ColKind {
      zfn ByteWidth<Self>: TNat::Value { ... }
  }
  impl<T: Type> zenum TVec<T> {
      zfn Head<K: TNat::Value, Self<N = TNat::Succ<K>>>: OfType<T> { ... }
  }
  ```
  `impl zenum|zstruct Dom { ... }` may also include pass-through Rust items
  (`pub macro_rules!`, `pub const fn`, helper types).
- **Definitional equality (`:=`) & directional eval (`Eval<L> = R`)**:
  - Index bindings: `I: DimIdx::Value<S := N>`, `V: TVec::Value<T, N := TNat::Succ<K>>`
  - `where` definitional equality: `where Size::Le<Cosize, BufLen> := TBool::True`
  - `where` directional evaluation (for type inference): `where Eval<Shape<LA>> = Shape2<R, K>`
  - For runtime kernels whose output shape is computed from input layouts, return `Grid<Eval<MakeLayout<Rows<LA>, Cols<LB>>>>` and constrain the shared inner dimension with `GridLayout::Cols<LA> := GridLayout::Rows<LB>` instead of adding independent `R`, `K`, `C` parameters (which force turbofish at call sites).
  - Hitting `recursion limit reached` / `E0275` on wide type-level arithmetic means the term is too deep, not that the crate limit should be raised (crate-root and test files may be read-only). Reduce depth with `_Let_d` DAG sharing, Karatsuba-style decomposition, or verify smaller widths first with `eval`/`check`.
  - For arithmetic/tower holes, validate each identity with `eval` / `check_eq` on concrete literals and fill one hole at a time (narrowest width first), preferring tool feedback over hand-deriving full bit-level circuits.
- **Regular Rust `fn` / `impl` / `unsafe impl` inside `du_t3::program!`**:
  Untagged `fn`, `impl`, and `unsafe impl` items placed directly inside
  `du_t3::program!` keep your runtime Rust in pure `::Value` color: `:=`,
  `Eval<L> = R`, `where ZfnCall<...>: Dom::Value<...>`, and
  `<ZfnCall<...> as Dom::Value>::item` are lowered automatically (with
  the evaluation requirements of registered `zfn` calls synthesized for you).
- **Importing & registering external items inside `program!`**:
  - **`[pub] use <tree>;`**: always emits Rust `use` statements, requires a
    qualified path, forbids `as _`, and supports per-leaf `is <kind>` (`zfn`,
    `ctor`, `zenum`, `zstruct`, `decl zfn`), group-trailing `{...} is <kind>`,
    `self is <kind>` inside braces (e.g.
    `use du_t3::std::TNat::{self is zenum, Zero is ctor, Succ is ctor, Add is zfn, Mul is zfn as NatMul};`),
    and `as Alias` (before or after `is <kind>`).
  - **`extern <tree>;`**: never emits Rust `use` statements; registers
    already-in-scope `zfn`, `zstruct`, and `decl zfn` paths (e.g.
    `extern TNat::{Add, Mul} is zfn;`, `extern { TFn, TFn2 } is decl zfn;`,
    `extern TPair is zstruct;`) so the compiler threads their evaluation and
    projection plumbing automatically. Rejects `zenum`/`ctor`, `pub extern`,
    and `as ...`.
- **Calling from DTT or Rust**:
  - Result expression is a bare application: **`MyFn<Args...>`** (or `Dom::Method<Receiver, Args...>`).
  - Project the normalized value with **`Eval<MyFn<Args...>>`** (and use quoting type aliases like `type Buf<N, T> = Buffer<Eval<N>, T>;` at runtime struct boundaries).
  - Inside `du_t3::program!`, write **`MyFn<Args...>: RetDom::Value`** in generic Rust `where` clauses; in plain Rust *outside* `du_t3::program!`, unevaluated `zfn` calls satisfy **`MyFn<Args...>: RetDom::Expr`**.
- **Runtime typestate handles (`Tx<'a, M, Depth>`)**:
  - Put state parameters on the struct as `M: Dom::Value`, `D: TNat::Value`.
  - Operations that **change** the index belong in a separate impl on the indexed form, not behind a boolean gate:
    ```rust
    impl<'a, M: TxMode::Value, D: TNat::Value> Tx<'a, M, TNat::Succ<D>> {
        pub fn rollback_savepoint(self) -> Tx<'a, M, D> { ... }
    }
    ```
    A `where IsSucc<D> := TBool::True` gate does not change `D`, so the returned type keeps the old depth.
  - Never write `D: IsDefEq<T>` directly on a `Value`-typed parameter in plain Rust (it collides with `D`'s canonical normal-form equality and triggers `E0284`, reported by the driver as `value_param_def_eq`):
    - Inside `du_t3::program!`, write `where D := TNat::Zero` (automatically flipped when the RHS is concrete/an expression) or `where TNat::EqNat<D, TNat::Zero> := TBool::True`.
    - Outside `du_t3::program!`, flip to `TNat::Zero: IsDefEq<D>`, gate with a boolean zfn (`TNat::EqNat<D, TNat::Zero>: IsDefEq<TBool::True>`), or specialize the `impl` head (`impl<'a, M: TxMode::Value> Tx<'a, M, TNat::Zero>`).

### 4. Pattern Matching (`match`), ATB Index Refinement & `=> !`

- **Non-indexed bare parameter**:
  ```rust
  use ColKind::intro::*;
  match Self {
      Int => TNat::lit!(8),
      Float => TNat::lit!(4),
      Text => TNat::lit!(16),
      Flag => TNat::lit!(1),
  }
  ```
- **Expression scrutinee or indexed GADT**: **must** annotate `as Dom::Value<...>`
  and bind **every** ATB index on the scrutinee:
  ```rust
  use du_t3::std::TVec::intro::*;
  match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> {
      VNil<ColSpec::AsType> => TNat::Zero,
      VCons<ColSpec::AsType, Head: ColSpec::Value, Tail: TVec::Value<ColSpec::AsType>> =>
          TNat::Add<ColKind::ByteWidth<<Head::Repr as ColRepr::Value>::Kind>, RowWidth<Tail>>,
  }
  ```
- **Arm pattern rules**:
  - Uniform domain parameters (`T`, `ColSpec::AsType`) are written **bare** in arm
    patterns (`VNil<ColSpec::AsType>`, `VCons<ColSpec::AsType, Head: ..., Tail: ...>`).
  - Constructor fields are written as **`Name: Bound`**.
  - When the scrutinee index rules out a constructor (e.g. `N = TNat::Succ<K>`
    rules out `VNil`), discharge it with **`=> !`**:
    ```rust
    match S as TVec::Value<ColSpec::AsType, N: TNat::Value = TNat::Succ<K>> {
        VNil<ColSpec::AsType> => !,
        VCons<ColSpec::AsType, Head: ColSpec::Value, Tail: TVec::Value<ColSpec::AsType>> => ...,
    }
    ```
    Inside the `VCons` arm, `Tail::N == K` is automatically unified in scope!
  - **Indexing a `TVec` with a `TFin`**: match on **`I: TFin::Value`** *first*
    with its own index ascription, then match `V` with **its own** index
    ascription (do not ascribe `V` to `Succ<K>` directly unless that equality
    already holds in scope), discharging `VNil => !` and carrying the refined
    index on the recursive tail:
    ```rust
    match I as TFin::Value<N: TNat::Value = I::N> {
        FZero<K: TNat::Value> => match V as TVec::Value<T, N: TNat::Value = V::N> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
        },
        FSucc<Prev: TFin::Value> => match V as TVec::Value<T, N: TNat::Value = V::N> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T, N = Prev::N>> =>
                VecIndex<T, Tail, Prev>,
        },
    }
    ```
  - **Equal-length `TVec` zip (`V2: TVec::Value<U, N = V1::N>`)**: match `V1`
    as `N = V1::N`, then inside `VCons` match `V2` as `N = V2::N`; in the
    `V2` `VCons` arm bind its tail with the refined equality
    `TailU: TVec::Value<U, N = Tail::N>` and recurse on `Tail`/`TailU`:
    ```rust
    match V1 as TVec::Value<T, N: TNat::Value = V1::N> {
        VNil<T> => TVec::VNil<TPair::AsType<T, U>>,
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
            match V2 as TVec::Value<U, N: TNat::Value = V2::N> {
                VNil<U> => !,
                VCons<U, HeadU: OfType<U>, TailU: TVec::Value<U, N = Tail::N>> => ...,
            },
    }
    ```
  - Use **`du_t3_mcp_suggest_arms`** (or `cargo du-t3 suggest-arms <Dom>`) to get
    exact arm skeletons and ATB hints instead of guessing.
- **Surface sugar (`v0.2` Wave 1)**:
  - **Suffixed literals (`{literal}_{Domain}`)**: any literal with an uppercase-initial suffix rewrites automatically to `{Domain}::lit!(literal)` (e.g. `0_TNat`, `10_TNat`, `"hi"_TStr`, `0xdeadbeef_TUint1024`). Lowercase Rust suffixes (`u8`, `usize`) are untouched.
  - **`if` / `else if` / `else`**: desugars lazily into nested `match Cond as TBool::Value` (supports optional `as MyBool::Value`; `else` is required).
  - **`match` / `if` in `let` RHSs**: `let X: Bound = match ...;` and `let X: Bound = if ...;` work directly inside compute blocks without extracting helper `zfn`s.
  - **Multi-scrutinee tuple `match (A, B)`**: desugars into nested decision-tree matches (no `_` wildcard — arms must be exhaustive).
  - **Inline `du_t3::eval!(...)`**: expands to `Eval<{expr}>` directly in any Rust type position outside `du_t3::program!`.

### 5. Compute Blocks (`let ...; tail`), Inline Struct Literals & Mixed Arms

- **Compute blocks** bind intermediate DTT results and compose with `match` or
  struct literals. Inside a `zfn` body, `let` bindings may appear directly at
  the top level (after any `use ...;` items) with no extra outer braces; inside
  a `match` arm, wrap them in `{ ... }`:
  ```rust
  Int => {
      let NullTy: NullableType::Value = WrapType<i64, Nullable>;
      ColRepr::Value {
          type Kind = Int;
          type Nullable = Nullable;
          type CellTy = NullableType::Ty<NullTy>;
          const KIND_TAG: &'static str = "Int";
          const IS_NULLABLE: bool = <NullTy as NullableType::Value>::IS_NULLABLE;
          fn format_value(cell: &Self::CellTy) -> String {
              <NullTy as NullableType::Value>::format_value(cell)
          }
      }
  },
  ```
- **Inline struct literals** (`Dom::Value<TArgs...> { type ...; const ...; fn ... }`)
  capture ambient and `let`-bound variables across `type`, `const`, and `fn`
  items automatically.
- **Mixing inline literals and external `Data<...>` witnesses in one `zfn`**:
  ```rust
  match S as TVec::Value<ColSpec::AsType, N: TNat::Value = S::N> {
      VNil<ColSpec::AsType> => SchemaOps::Value<TVec::VNil<ColSpec::AsType>> {
          type Cols = Columns::Empty;
          type Row = Row::Empty;
          fn new_cols() -> Columns::Empty { Columns::Empty }
          ...
      },
      VCons<ColSpec::AsType, Head: ColSpec::Value, Tail: TVec::Value<ColSpec::AsType>> =>
          SchemaOps::Data<
              TVec::VCons<ColSpec::AsType, Head, Tail>,
              ConsSchemaOps<Head, Tail, BuildSchemaOps<Tail>>,
          >,
  }
  ```

### 6. First-Class Pi Signatures (`decl zfn`) & Attachments (`impl zfn ...`)

- **Signature declaration** (`{ TArgs... }` type-level parameters + `<IArgs...>` call arguments + `-> Ret`):
  ```rust
  decl zfn BinOp { T: Type } <X: OfType<T>, Y: OfType<T>> -> OfType<T>;
  ```
- **Attachment** of a `zfn` to a `decl zfn` signature (at least one of the signature or the target must be declared in the current `program!` block; write a 1-line local `zfn` for partial application or wrapping an upstream `zfn` for an upstream signature):
  ```rust
  zfn Inc<X: TNat::Value>: TNat::Value { TNat::Succ<X> }
  impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Inc<X>;
  ```
- **Passing & calling Pi terms**:
  `TFn::Lambda<TNat::AsType, TNat::AsType, Inc__Lambda>` implements
  `TFn::Value<TNat::AsType, TNat::AsType>` and is called via
  `TFn::App<A, B, F, X>` (register already-in-scope `decl zfn`s with
  `extern TFn is decl zfn;` or import with `use du_t3::std::TFn is decl zfn;`).

### 7. Definitional Equality & Standard Library (`du_t3::std::*`)

- Assert definitional equality in tests with `assert_defeq::<L, R>()` (exported by `du_t3::setup!()` / `du_t3::assert_defeq`):
  ```rust
  assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(5)>();
  ```
- **`du_t3::std` quick reference**:
  - `TBool`: `True`, `False`, `Not`, `And`, `Or`, `Reify` / `TBool::to_bool::<B>()`
  - `TNat`: `Zero`, `Succ<N>`, `TNat::lit!(n)`, `Add`, `Sub`, `Mul`, `EqNat`, `Reify` / `TNat::to_usize::<N>()`
  - `TOrdering`: `Less`, `Equal`, `Greater`
  - `TFin`: `<N: TNat::Value> -> Type`, `FZero<K>`, `FSucc<I>`, `TFin::lit!(i below n)`, `Reify` / `TFin::to_usize::<I>()`
  - `TOption<T>`: `None<T>`, `Some<T, Val>`
  - `TResult<T, E>`: `Ok<T, E, Val>`, `Err<T, E, ErrVal>`
  - `TPair<A, B>`: `zstruct` with `type Fst: OfType<A>; type Snd: OfType<B>;`
  - `TList<T>`: `Nil<T>`, `Cons<T, Head, Tail>`, `TList::lit![T; a, b]`, `Map`, `Append`
  - `TVec<T>`: `<N: TNat::Value> -> Type`, `VNil<T>`, `VCons<T, Head, Tail>`, `TVec::lit![T; a, b]`, `Head`, `Tail`, `Index`, `Append`, `Zip`, `Map`, `Snoc`, `Reverse`
  - `TFn`: `decl zfn TFn { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;` (`TFn::Lambda`, `TFn::App`)

---

## Interactive `?name` Typed-Hole & MCP Workflow

Use named typed holes (`?base`, `?step`, `?res`, ...) whenever writing
non-trivial `zfn`s, indexed matches, compute blocks, or struct literals:

1. Place unique `?name` holes in any expression, match arm, scrutinee, `let`
   RHS, block tail, or struct-literal `type` field / type arg. (Anonymous `?`
   and Rust keywords like `?type` are rejected; names must be unique per `zfn`.)
2. Paginate holes with **`du_t3_mcp_list_holes`** (CLI: `cargo du-t3 list-holes --json`)
   and deep-dive one with **`du_t3_mcp_inspect_hole`** (CLI:
   `cargo du-t3 inspect-hole <hole> --json`) to see its structural site,
   `context`, `goal.direct`, `goal.indirect`, solver-validated `suggestions`,
   and paste-ready `matchable_bindings`. Use **`du_t3_mcp_inspect_goal`** at a
   cursor for the surrounding proof context.
3. Batch speculatively test fills with **`du_t3_mcp_fill_holes`** (`apply: false`,
   supports progressive sub-holes like `TNat::Succ<?rest>`), then commit clean
   fills with `apply: true`. `du_t3_mcp_check` hides `typed_hole` diagnostics by
   default (`include_holes: true` includes them) and always returns a compact
   `holes_summary`.

### MCP Tools & CLI Equivalents

Iterate with the in-process tools, then verify with the full Cargo pipeline:
**`du_t3_mcp_check`** runs every DTT check in seconds while editing; finish
each iteration with **`du_t3_mcp_cargo_verify`** (`mode: check | test | doc`),
which runs Cargo's complete manifest/target/build-script pipeline under a
deadline (the authoritative check).

| MCP Tool | CLI Command | Purpose |
|---|---|---|
| `du_t3_mcp_check` | `cargo du-t3 check --json [--include-holes]` | Run all DTT checks + holes summary |
| `du_t3_mcp_list_holes` | `cargo du-t3 list-holes [--file/--owner/--limit/--offset]` | Paginated compact hole index |
| `du_t3_mcp_inspect_hole` | `cargo du-t3 inspect-hole <hole> [--max-functions N]` | Deep-dive one hole + matchable bindings |
| `du_t3_mcp_fill_holes` | `cargo du-t3 fill-holes --fill <hole>=<expr> ... [--apply]` | Batch test / apply hole fills in one pass |
| `du_t3_mcp_list_program` | `cargo du-t3 list-program [--file/--module/--kind]` | Scoped program index (counts, modules, items) |
| `du_t3_mcp_list_domain` | `cargo du-t3 list-domain <Dom> --json` | Full local/stdlib domain details + zfns/macros |
| `du_t3_mcp_find_by_type` | `cargo du-t3 find-by-type [--returns/--takes/--file]` | Search functions/constructors by bounds |
| `du_t3_mcp_show_definition` | `cargo du-t3 show-definition <Name> --json` | Surface source snippet + enclosing imports |
| `du_t3_mcp_suggest_arms` | `cargo du-t3 suggest-arms <Dom>` | Paste-ready match arms + ATB hints |
| `du_t3_mcp_inspect_goal` | `cargo du-t3 inspect-goal <file>:<line>:<col>` | Goal & context at cursor |
| `du_t3_mcp_eval` | `cargo du-t3 eval "<expr or block>" --json` | Normalize expression/block (unfolding zstructs) + infer type |
| `du_t3_mcp_check_eq` | `cargo du-t3 check-eq "<lhs>" "<rhs>" --json` | Decide `IsDefEq` |
| `du_t3_mcp_analysis` | `cargo du-t3 analysis --stage ... --out-dir <dir>` | Export `macro.json`, `expanded.rs`, `abi.json`, `dtt.json` (crate or inline `--code`) |
| `du_t3_mcp_cargo_verify` | `cargo du-t3 cargo-verify --mode check\|test\|doc` | Full Cargo pipeline (manifest, targets, build scripts) |

### Using `rust-analyzer` Alongside `du_t3_mcp`

When a `rust-analyzer` MCP server is available alongside `du_t3_mcp`:

1. **Solve `du_t3::program!` first — get `du_t3_mcp_check` green before querying `rust-analyzer`.**
   Unfinished holes or errors inside `du_t3::program!` leave proc-macro expansion incomplete, making `rust-analyzer`'s symbol table and type inference noisy. Finish and verify the DTT layer with `du_t3_mcp_*` first so every emitted `Dom::{AsType, Value, Data, AsDynTrait, ...}` module expands cleanly.
2. **Use `rust-analyzer` for ordinary Rust userspace code** (hover types, go-to-definition, references, document symbols, completions, and ordinary-Rust diagnostics outside `du_t3::program!`).
3. **Treat `du_t3_mcp_check` and `du_t3_mcp_cargo_verify` as the sole authority** for `du_t3::program!` trait bounds, DTT diagnostics, and final verification (`rust-analyzer`'s internal trait solver can disagree with `rustc` on deep DTT bounds — trust `cargo_verify`).

---

## Stable `rustc` Error-Code Quick Map

- **`E0046`** — Non-exhaustive `match` (missing arm) or missing `zstruct` item.
- **`E0277`** — Type mismatch, closed-world seal violation, missing call
  evaluation bound, or unfilled `?name` typed hole.
- **`E0271`** — Arm field bound or ATB index projection mismatch (`N = ...`).
- **`E0119`** — Duplicate/overlapping match arm (determinism).
- **`E0275`** — Non-terminating recursion or overflow preemption.
