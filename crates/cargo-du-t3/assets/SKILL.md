---
name: du-t3
description: Write, verify, and interactively develop dependent-type-level Rust programs with `du-t3` (`du_t3::program!`), named `?name` typed holes, and `cargo du-t3` CLI / MCP tools.
---

# `du-t3` Userspace Handbook & Workflow

`du-t3` (**Dependent Uniform Type Theory in Traits**) lowers `du_t3::program!`
into pure Rust traits so `rustc`'s trait solver performs type checking,
normalization, exhaustiveness, closure sealing, and determinism checks, while
`cargo-du-t3` adds proactive diagnostics, Size-Change Termination (SCT),
`IsDefEq` checks, and interactive named typed holes (`?name`).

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
      Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>>,
  }
  ```
- **ATB-indexed GADT (`<Indices...> -> Type`)**:
  ```rust
  zenum TVec<T: Type>: <N: TNat::AsTrait> -> Type {
      VNil<T> => TVec::AsTrait<T, N = TNat::Zero>,
      VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T, N = NPrev>>
          => TVec::AsTrait<T, N = TNat::Succ<NPrev>>,
  }
  ```
  Fresh index identifiers like `NPrev` inside a field bound desugar
  automatically to `Tail::N`.
- **Stateful `zenum` constructors (named runtime fields)**:
  Any constructor (plain, parameterized, or indexed GADT) may carry named
  runtime fields in `{ field: Ty, ... }`:
  ```rust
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
  ```
  - Emits `pub struct Cons<...> { pub value: ..., pub rest: ..., _dtt_phantom: ... }`
    and a plain **`pub fn new(value: ..., rest: ...) -> Self`** hiding
    `_dtt_phantom`.
  - Constructors without `{ ... }` remain ZST unit/tuple structs (`Row::Empty`).
- **Emitted domain paths**:
  - `Dom::AsType<Params..., Indices...>` — reflected type term (for `TypeCheck<...>`)
  - `Dom::AsTrait<Params..., Idx = Val>` — trait judgement (carries index ATBs `Self::Idx`)
  - `Dom::intro::*` — constructors (also re-exported directly as `Dom::Ctor`)

### 2. Dependent Records (`zstruct`)

`zstruct` accepts full Rust associated-type / GAT syntax, optional bounds,
default `const`s, and runtime `fn` items (with optional default bodies):

```rust
zstruct ColRepr {
    type Kind: ColKind::AsTrait;     // DTT-bounded associated type
    type Nullable: TBool::AsTrait;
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
    `.as_inner()`, `.as_inner_mut()`) implementing `Dom::AsTrait<Params...>`.
  - `Dom::AsTrait<Params...>` — DTT judgement trait exposing every `type`, `const`, and `fn`.
  - `Dom::AsDynTrait<Params...>` — auto-emitted object-safe trait containing
    every dyn-compatible `&self` / `&mut self` non-generic method whose signature
    does not mention `Self` (blanket-implemented for all `T: Dom::AsTrait`).
  - Top-level projections: `Dom::Field<Params..., D>` (and `Dom::Obj<Params..., D, X>`
    for GATs).
- **Lifetimes on `zstruct` `fn` items**: prefer **elided lifetimes**
  (`fn get(cols: &Cols) -> &ColumnBuf<Self::Col>;`) over explicit late-bound
  `< 'a >` generics (explicit late-bound lifetimes fail turbofish forwarding
  with `E0794`). For callbacks, use `<F: FnMut(&dyn ColumnView::AsDynTrait)>`.

### 3. Functions (`zfn`) & Domain Methods (`impl Dom { ... }`)

- **Top-level `zfn`** (DTT-bounded, Rust-trait-bounded, or unbounded params):
  ```rust
  zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::AsTrait>: NullableType::AsTrait {
      match Nullable { ... }
  }
  ```
- **Module-attached `impl Dom { ... }`** (and parameterized `impl<T: Type> Dom<T> { ... }`):
  ```rust
  impl ColKind {
      zfn ByteWidth<Self>: TNat::AsTrait { ... }
  }
  impl<T: Type> TVec<T> {
      zfn Head<K: TNat::AsTrait, Self<N = TNat::Succ<K>>>: TypeCheck<T> { ... }
  }
  ```
  `impl Dom { ... }` may also include pass-through Rust items (`pub macro_rules!`,
  `pub const fn`, helper types).
- **Calling from DTT or Rust**:
  - Result expression: `MyFn::Call<Args...>` (or `Dom::Method::Call<Receiver, Args...>`).
  - In generic Rust `where` clauses, add **`(): MyFn::CanCall<Args...>`** whenever
    `MyFn::Call<Args...>` appears under generic parameters.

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
- **Expression scrutinee or indexed GADT**: **must** annotate `as Dom::AsTrait<...>`
  and bind **every** ATB index on the scrutinee:
  ```rust
  use du_t3::std::TVec::intro::*;
  match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
      VNil<ColSpec::AsType> => TNat::Zero,
      VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
          TNat::Add::Call<ColKind::ByteWidth::Call<<Head::Repr as ColRepr::AsTrait>::Kind>, RowWidth::Call<Tail>>,
  }
  ```
- **Arm pattern rules**:
  - Uniform domain parameters (`T`, `ColSpec::AsType`) are written **bare** in arm
    patterns (`VNil<ColSpec::AsType>`, `VCons<ColSpec::AsType, Head: ..., Tail: ...>`).
  - Constructor fields are written as **`Name: Bound`**.
  - When the scrutinee index rules out a constructor (e.g. `N = TNat::Succ<K>`
    rules out `VNil`), discharge it with **`=> !`**:
    ```rust
    match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
        VNil<ColSpec::AsType> => !,
        VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> => ...,
    }
    ```
    Inside the `VCons` arm, `Tail::N == K` is automatically unified in scope!
  - **Indexing a `TVec` with a `TFin`**: match on **`I: TFin::AsTrait`** *first*
    (`FZero<K>` / `FSucc<Prev>`), then delegate to helper `zfn`s parameterized
    by a **bare** `K: TNat::AsTrait` (`S: TVec::AsTrait<..., N = TNat::Succ<K>>`
    and `Prev: TFin::AsTrait<N = K>`) — bare `K` unifies automatically with
    `Tail::N` inside the `VCons` arm, while `VNil => !` is discharged as
    impossible.
  - Use **`du_t3_mcp_suggest_arms`** (or `cargo du-t3 suggest-arms <Dom>`) to get
    exact arm skeletons and ATB hints instead of guessing.

### 5. Compute Blocks (`let ...; tail`), Inline Struct Literals & Mixed Arms

- **Compute blocks** bind intermediate DTT results and compose with `match` or
  struct literals. Inside a `zfn` body, `let` bindings may appear directly at
  the top level (after any `use ...;` items) with no extra outer braces; inside
  a `match` arm, wrap them in `{ ... }`:
  ```rust
  Int => {
      let NullTy: NullableType::AsTrait = WrapType::Call<i64, Nullable>;
      ColRepr::AsTrait {
          type Kind = Int;
          type Nullable = Nullable;
          type CellTy = NullableType::Ty<NullTy>;
          const KIND_TAG: &'static str = "Int";
          const IS_NULLABLE: bool = <NullTy as NullableType::AsTrait>::IS_NULLABLE;
          fn format_value(cell: &Self::CellTy) -> String {
              <NullTy as NullableType::AsTrait>::format_value(cell)
          }
      }
  },
  ```
- **Inline struct literals** (`Dom::AsTrait<TArgs...> { type ...; const ...; fn ... }`)
  capture ambient and `let`-bound variables across `type`, `const`, and `fn`
  items automatically.
- **Mixing inline literals and external `Data<...>` witnesses in one `zfn`**:
  ```rust
  match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
      VNil<ColSpec::AsType> => SchemaOps::AsTrait<TVec::VNil<ColSpec::AsType>> {
          type Cols = Columns::Empty;
          type Row = Row::Empty;
          fn new_cols() -> Columns::Empty { Columns::Empty }
          ...
      },
      VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
          SchemaOps::Data<
              TVec::VCons<ColSpec::AsType, Head, Tail>,
              ConsSchemaOps<Head, Tail, BuildSchemaOps::Call<Tail>>,
          >,
  }
  ```

### 6. First-Class Pi Signatures (`decl zfn`) & Attachments (`impl ... as ...`)

- **Signature declaration** (single `<...>` telescope — never `(...)`):
  ```rust
  decl zfn BinOp<T: Type, X: TypeCheck<T>, Y: TypeCheck<T>>: TypeCheck<T>;
  ```
- **Ad-hoc attachment** of a `zfn` to a `decl zfn` signature:
  ```rust
  impl<X: TypeCheck<TNat::AsType>> Inc<X> as TFn<A = TNat::AsType, B = TNat::AsType>(X)
  where
      X: TNat::AsTrait;
  ```
- **Passing & calling Pi terms**:
  `TFn::Lambda<TNat::AsType, TNat::AsType, Inc::AsTerm>` and
  `TFn::Call<A, B, F, X>`.

### 7. Definitional Equality & Standard Library (`du_t3::std::*`)

- Assert definitional equality in tests:
  ```rust
  fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}
  ```
- **`du_t3::std` quick reference**:
  - `TBool`: `True`, `False`, `Not`, `And`, `Or`, `Reify` / `TBool::to_bool::<B>()`
  - `TNat`: `Zero`, `Succ<N>`, `TNat::lit!(n)`, `Add`, `Sub`, `Mul`, `EqNat`, `Reify` / `TNat::to_usize::<N>()`
  - `TOrdering`: `Less`, `Equal`, `Greater`
  - `TFin`: `<N: TNat::AsTrait> -> Type`, `FZero<K>`, `FSucc<I>`, `TFin::lit!(i below n)`, `Reify` / `TFin::to_usize::<I>()`
  - `TOption<T>`: `None<T>`, `Some<T, Val>`
  - `TResult<T, E>`: `Ok<T, E, Val>`, `Err<T, E, ErrVal>`
  - `TPair<A, B>`: `zstruct` with `type Fst: TypeCheck<A>; type Snd: TypeCheck<B>;`
  - `TList<T>`: `Nil<T>`, `Cons<T, Head, Tail>`, `TList::lit![T; a, b]`, `Map`, `Append`
  - `TVec<T>`: `<N: TNat::AsTrait> -> Type`, `VNil<T>`, `VCons<T, Head, Tail>`, `TVec::lit![T; a, b]`, `Head`, `Tail`, `Index`, `Append`, `Zip`, `Map`, `Snoc`, `Reverse`
  - `TFn`: `decl zfn TFn<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;` (`TFn::Lambda`, `TFn::Call`)

---

## Interactive `?name` Typed-Hole & MCP Workflow

Use named typed holes (`?base`, `?step`, `?res`, ...) whenever writing
non-trivial `zfn`s, indexed matches, compute blocks, or struct literals:

1. Place unique `?name` holes in any expression, match arm, scrutinee, `let`
   RHS, block tail, or struct-literal `type` field / type arg. (Anonymous `?`
   and Rust keywords like `?type` are rejected; names must be unique per `zfn`.)
2. Inspect holes with **`du_t3_mcp_get_holes`** (CLI: `cargo du-t3 holes --json`)
   or at a cursor with **`du_t3_mcp_inspect_goal`** to see `site`, `context`,
   `goal.direct`, `goal.indirect`, and solver-validated `suggestions`.
3. Speculatively test fills with **`du_t3_mcp_fill_hole`** (`apply: false`,
   supports progressive sub-holes like `TNat::Succ<?rest>`), then commit clean
   fills with `apply: true`.

### MCP Tools & CLI Equivalents

Iterate with the fast in-process tools, then verify with the full Cargo
pipeline: **`du_t3_mcp_check_fast`** runs every DTT check in seconds while
editing; finish each iteration with **`du_t3_mcp_cargo_check_full`**, which
runs Cargo's complete manifest/target/build-script pipeline (the
authoritative check, equivalent to `cargo du-t3 check` from the shell).

| MCP Tool | CLI Command | Purpose |
|---|---|---|
| `du_t3_mcp_check_fast` | — (in-process) | Run all Phase 2A/2B checks fast, for iteration |
| `du_t3_mcp_cargo_check_full` | `cargo du-t3 check` | Full `cargo check` pipeline (manifest, targets, build scripts) |
| `du_t3_mcp_list_program` | `cargo du-t3 list --json` | Discover all `zenum`, `zstruct`, `decl zfn`, `zfn`, holes |
| `du_t3_mcp_show_definition` | `cargo du-t3 show-definition <Name> --json` | Show surface source snippet |
| `du_t3_mcp_suggest_arms` | `cargo du-t3 suggest-arms <Dom>` | Paste-ready match arms + ATB hints |
| `du_t3_mcp_get_holes` | `cargo du-t3 holes --json` | List all `?name` holes, goals, suggestions |
| `du_t3_mcp_inspect_goal` | `cargo du-t3 inspect-goal <file> <line> [col]` | Goal & context at cursor |
| `du_t3_mcp_fill_hole` | `cargo du-t3 fill-hole <hole> "<expr>" [--apply]` | Test / apply hole fill |
| `du_t3_mcp_eval` | `cargo du-t3 eval "<expr or block>" --json` | Normalize expression or block + infer type (import local items with `use crate::...;`) |
| `du_t3_mcp_check_eq` | `cargo du-t3 check-eq "<lhs>" "<rhs>" --json` | Decide `IsDefEq` (import local items with `use crate::...;`) |

---

## Stable `rustc` Error-Code Quick Map

- **`E0046`** — Non-exhaustive `match` (missing arm) or missing `zstruct` item.
- **`E0277`** — Type mismatch, closed-world seal violation, missing `CanCall`
  bound, or unfilled `?name` typed hole.
- **`E0271`** — Arm field bound or ATB index projection mismatch (`N = ...`).
- **`E0119`** — Duplicate/overlapping match arm (determinism).
- **`E0275`** — Non-terminating recursion or overflow preemption.
