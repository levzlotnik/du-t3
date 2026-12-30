# Reading Diagnostics & Troubleshooting

Every error you hit in `du-t3` comes from one of three layers:
1. **Macro syntax errors** (`error: du_t3::program!: ...`): caught during proc-macro expansion with exact token spans.
2. **Driver `[dtt]` diagnostics** (`error: [dtt] ...`): exhaustiveness, termination, typed-hole, and normalized `IsDefEq` checks from `cargo-du-t3`.
3. **Plain `rustc` error codes** (`E0046`, `E0107`, `E0277`, `E0271`, `E0119`, `E0220`, `E0603`, `E0275`, `E0311`, `E0521`, `E0599`): the underlying trait-solver obligations enforced even under plain stable `cargo check`.

Below are the most common userspace errors with **before/after fixes**. For the full error-code tables backed by all 76 UI test fixtures, see [Type Theory Rosetta Stone & Error Maps](../05-internals/type-theory-and-errors.md).

---

## 1. Common `[dtt]` Diagnostics & Before/After Fixes

### 1.1 `missing_match_arm` (`rustc`: `E0046`)
- **Symptom**: `non-exhaustive match on Dom in MyFn: missing Ctor`.
- **Span anchoring**: under plain `rustc`, `E0046` lands on generated matcher boilerplate. Under `cargo du-t3 check`, the driver catches the missing arm before the raw trait-solver error and anchors the `[dtt]` diagnostic **directly on the `zfn` name** with a paste-ready arm.
- **Fix**: Add the missing arm from the `= help:` note (or run `cargo du-t3 suggest-arms Dom`). If a GADT index makes the arm unreachable (like `VNil` when `N = TNat::Succ<K>`), mark it impossible with `=> !`:

```rust
match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
    VNil<T> => !,
    VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
}
```

### 1.2 `missing_atb` (`rustc`: `E0107` + `[dtt]`)
- **Symptom**: `[dtt] match on indexed domain TVec in MyFn must explicitly bind index N via N = ...` (plain `rustc` also reports `E0107: trait takes 2 generic arguments but 1 generic argument was supplied` on the ascription). Here "ATB" stands for *associated type bound* (e.g. `N: TNat::Value = ...`).
- **Before (rejected)**:
  ```rust,driver_error
  match V as TVec::Value<T> { /* missing `N: TNat::Value = V::N` */ }
  ```
- **After (compiles)**:
  ```rust
  match V as TVec::Value<T, N: TNat::Value = V::N> { /* ... */ }
  ```
  Always include **both** the index bound (`: TNat::Value`) and its equality (`= V::N` or `= TNat::Succ<K>`). The driver's help line spells it out: ``write `TVec::Value<..., N = ...>` in the `match ... as ...` scrutinee type``.

### 1.3 `arm_bound_mismatch` (`rustc`: `E0271`)
- **Symptom**: A pattern field's declared bound disagrees with the constructor's parameter bound, or a forged index refinement (`Tail: TVec::Value<T, N = TNat::Zero>` on a tail whose length is `Succ<K>`) is rejected with `E0271` (never `E0276`).
- **Before (rejected)**:
  ```rust,does_not_compile
  match N {
      TNat::Zero => TNat::Zero,
      TNat::Succ<K: TBool::Value> => TNat::Zero, // the ctor declares `K: TNat::Value`, not `TBool::Value`
  }
  ```
- **After (compiles)**: Match the constructor's parameter bound (`K: TNat::Value`). You *can* narrow a polymorphic `OfType<Dom::AsType>` field to a concrete domain bound, add `+ 'static` (`Head: ColSpec::Value + 'static`), or refine an index against a binding in scope (`Tail: TVec::Value<ColSpec::AsType, N = K>`).

### 1.4 `non_termination` (`rustc`: `E0275` at call sites)
- **Symptom**: `[dtt] potential non-termination in Loop: recursive call cycle has no strictly decreasing structural parameter`.
- **Before (rejected by SCT)**:
  ```rust,driver_error
  zfn BadRec<N: TNat::Value>: TNat::Value {
      match N {
          TNat::Zero => TNat::Zero,
          TNat::Succ<K: TNat::Value> => BadRec<N>, // passed `N` instead of `K`
      }
  }
  ```
- **After (compiles)**: Pass the pattern-unpacked predecessor `K` (`BadRec<K>`), which is strictly smaller than `N`.
- **Mutual cycles**: Size-Change Termination also catches cross-`zfn` loops and reports the exact cycle instead of letting plain `rustc` hit `E0275` overflow:

  ```text
  error: [dtt] potential non-termination in `Ping`: recursive call cycle has no strictly decreasing structural parameter
    --> src/lib.rs:6:9
     |
  6 |     zfn Ping<N: TNat::Value>: TNat::Value {
     |         ^^^^
     |
     = help: ensure every recursive call passes a strictly smaller pattern-bound subterm along some parameter
     = note: cycle: Ping -> Pong -> Ping

  error: [dtt] potential non-termination in `Pong`: recursive call cycle has no strictly decreasing structural parameter
  ...
     = note: cycle: Pong -> Ping -> Pong

  error: aborting due to 2 previous errors
  ```

### 1.5 `return_type_mismatch` / `let_bound_mismatch`
- **Symptom**: the body evaluates to the wrong domain, or a `let` binding's declared bound disagrees with its right-hand side.
- **Before (rejected)**: returning a `TNat` term from a `TBool::Value` function:
  ```rust,does_not_compile
  du_t3::program! {
      extern TNat::Add is zfn;
      zfn BadReturn<N: TNat::Value>: TBool::Value {
          TNat::Add<N, N>
      }
  }
  ```
  Plain `rustc` surfaces internal trait-solver noise (`E0277` about `Sealed` and `TBool::Elim` not being implemented). `cargo du-t3 check` replaces it with one clear line:
  ```text
  error: [dtt] return expression `du_t3::std::TNat::Add<N, N>` in `BadReturn` does not satisfy `du_t3::std::TBool::Value` (found `du_t3::std::TNat::AsType`)
  ```
- **Let-bound variant**:
  ```text
  error: [dtt] let binding `S` in `BadLetRecursive` expects `Mode::Value`, but `Double<N>` has type `Nat::AsType`
    --> src/lib.rs:15:13
     |
  15 |             let S: Mode::Value = Double<N>;
     |             ^^^
  ```
- **After (compiles)**: return a term of the declared domain (`match B { TBool::True => X, TBool::False => Y }`) and give each `let` binding the `Dom::Value` bound matching its right-hand side.

### 1.6 `assert_eq_mismatch` (`rustc`: `E0271` / `E0277` on `IsDefEq`)
- **Symptom**: `[dtt] definitional equality failed: expected ..., found ...`.
- **Debug recipe**: run `cargo du-t3 check-eq "<lhs>" "<rhs>"` (or `cargo du-t3 eval` on each side). If one side fails to reduce and stays stuck as `MyFn<...>`, verify that every argument satisfies `MyFn`'s domain bounds and `where` clauses.
- **Tip — index equality syntax**: inside `du_t3::program!` `where` clauses, write `N := TNat::Add<A, B>` (with `:=`, which lowers to `IsDefEq`) or `Eval<TNat::Add<A, B>> = N` rather than Rust's `=` on unnormalized expressions.

### 1.7 `incomplete_struct_literal` (`rustc`: `E0046`)
- **Symptom**: `incomplete Config literal in MyFn: missing const MAX_RETRIES`.
- **Fix**: Supply every non-defaulted `type`, `const`, and `fn` item declared on `zstruct Config`.

### 1.8 `non_structural_recursion`: the `below` Course-of-Values Trap (`rustc`: `E0277`)
- **Symptom**: growing recursion (`Succ<K> => Grow<Succ<Succ<K>>>`) is rejected **at definition time** even with zero call sites:
  ```text
  error[E0277]: `Succ<Succ<K>>` is not a structurally smaller sub-term available in `__Below`
    --> src/lib.rs:10:13
     |
  10 |             TNat::Succ<K: TNat::Value> => Grow<TNat::Succ<TNat::Succ<K>>>,
     |             ^^^^ non-structural / potentially non-terminating recursive call rejected by `below`
     |
     = note: course-of-values `below` recursion stores answers only for structurally smaller sub-terms:
             make the recursive call target a strict sub-term of the scrutinee (e.g. a pattern-bound field
             rather than `Succ<...>` of the whole argument)
  ```
- Under `cargo du-t3 check`, the driver adds the note ``[dtt] non-structural recursive call rejected by course-of-values `below` ``.
- **Fix**: recurse on a pattern-bound sub-term (`Grow<K>`). See [Recursion Patterns & Guaranteed Termination](../02-language/recursion-and-termination.md) for multi-step recursion.

### 1.9 Missing `extern` / `use ... is zfn` (Unthreaded External Calls)
- **Symptom**: calling an external `zfn` by qualified path (`TNat::Add<N, N>`) **without** registering it via `extern ... is zfn` or importing it via `use ... is zfn` produces a wall of plain-`rustc` errors:
  ```text
  error[E0277]: `<N as Elim>::Rec<Matcher<N>>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
  error[E0277]: `<<N as HasEval>::__NF as Elim>::Rec<Matcher<<N as HasEval>::__NF>>` does not satisfy `HasEval`: ...
  ```
  A qualified path alone does not bring the external `zfn`'s evaluation plumbing into the current `program!` block, so `rustc` cannot normalize the call.
- **Fix**: register the already-in-scope path with `extern` (or import it with `use ... is zfn`) inside the same `program!` block:
  ```rust,compiles
  du_t3::setup!();
  use du_t3::std::TNat;

  du_t3::program! {
      extern TNat::Add is zfn;   // registers the already-in-scope path `TNat::Add<A, B>`

      zfn WithImport<N: TNat::Value>: TNat::Value {
          TNat::Add<N, N>
      }
  }
  ```
  (Or `use TNat::Add is zfn;` to also bind the short name `Add` and `Add__Lambda`; similarly use `extern MyRecord is zstruct;` or `extern TFn is decl zfn;` for already-in-scope external records and Pi signatures.) Functions, `decl zfn` signatures, and `zstruct` projections defined in the same `program!` block resolve automatically; only *external* items need `extern` or `use ... is <kind>`.

---

## 2. Plain-`rustc` `on_unimplemented` Message Quick Reference

`du-t3` attaches `#[diagnostic::on_unimplemented]` messages so even plain `cargo check` explains what went wrong:

| Trait / carrier | Message | Typical cause |
|---|---|---|
| `HasEval` | `` `{Self}` does not satisfy `HasEval`: this expression has no normal form (`__NF`) `` | Unfilled `?name` hole (the note points to `cargo du-t3 list-holes` / `fill-holes`), missing `extern` / `use ... is zfn` (§1.9), or a stuck projection |
| `IsDefEq<Rhs>` | `` `{Self}` is not definitionally equal to `{Rhs}`: `IsDefEq` failed after normalization under `HasEval` `` | A `where`-clause equality that doesn't reduce (check both sides with `cargo du-t3 eval`) |
| `Type` | `` `{Self}` does not satisfy `Type`: this expression is not a type former `` | Passing a value/trait where `Dom::AsType` is expected |
| `InferType` | `` `{Self}` does not satisfy `InferType`: this expression carries no inferable type `` | A hole or unregistered external `zfn` call in a type position |
| `Normalizes` | `` `{Self}` does not satisfy `Normalizes`: this expression does not infer a type and evaluate to a typed idempotent normal form `` | Expression that doesn't evaluate to a typed normal form |
| `OfType<T>` | `` `{Self}` does not satisfy `OfType`: the inferred type of this expression is not the target type `` | An `OfType<T>` value used where a concrete domain was expected |
| `Dom::Value` | `` `{Self}` does not satisfy `Dom::Value`: not a computable `Dom` term `` (`record term` for `zstruct`, `Pi term` for `decl zfn`) | Wrong domain or external Rust type passed to a `Dom::Value` bound |
| `Sealed` | `` `{Self}` cannot implement the `Sealed` trait of the `Dom` domain: DTT domains are closed to external implementors `` | Trying to implement a domain trait manually outside `program!` |
| `Fn` evaluation carrier | `cannot evaluate `Fn<...>`` | Missing evaluation bound on an external/generic call, or a return-type mismatch |
| Compute-block carrier | `cannot evaluate the `let` bindings of this compute block` / `cannot evaluate compute block` | A `let` RHS whose type doesn't match its declared bound |
| Match / arm carrier | `cannot evaluate match arm `Ctor`` / `cannot evaluate nested `match`` | An arm body that misses the return bound, or a nested `match` missing its `as ...` ascription |
| `_ReturnCheck` | `the body of this function does not satisfy the declared return bound (`_ReturnCheck`)` | Direct (non-`match`) body whose result misses the return domain (§1.5) |
| `Dtt::BelowLookup` | `` `{Target}` is not a structurally smaller sub-term available in `{Self}` `` | Growing/non-structural recursion (§1.8) |

---

## 3. Subtle Rust & Trait-Solver Pitfalls

### Pitfall 1: Reifying a `zfn` Call Over an Abstract Generic in Plain Rust Code

Outside `du_t3::program!`, converting a computed `TNat` into a runtime `usize` needs **both** the `::Expr` call bound and the `Reify` bound (or move the `fn`/`impl` inside `du_t3::program!` with `extern RowWidth is zfn;` / `use crate::schema::RowWidth is zfn;` and write `RowWidth<S>: TNat::Value`, which the macro lowers automatically):

<div class="dtt-flow" data-preset="interop" data-titles="Broken|Plain-Rust fix (::Expr + Reify)|Inside-program! fix (::Value + use ... is zfn)" data-legend="1:Missing / lowered call bound|2:Reify on Eval<...>|3:Import cross-module zfn">

```rust,pane-rust
pub fn bad_width<
    S: TVec::Value<ColSpec::AsType>,
>() -> usize {
    /*[1*/TNat::to_usize::<RowWidth<S>>()/*]*/
    // missing `RowWidth<S>: TNat::Expr`
    // and `Eval<RowWidth<S>>: TNat::Reify`
}
```

```rust,pane-rust
pub fn row_width<
    S: TVec::Value<ColSpec::AsType>,
>() -> usize
where
    /*[1*/RowWidth<S>: TNat::Expr,/*]*/
    /*[2*/Eval<RowWidth<S>>: TNat::Reify,/*]*/
{
    TNat::to_usize::<RowWidth<S>>()
}
```

```rust,pane-surface
du_t3::program! {
    /*[3*/use crate::schema::RowWidth is zfn;/*]*/

    pub fn row_width<
        S: TVec::Value<ColSpec::AsType>,
    >() -> usize
    where
        /*[1*/RowWidth<S>: TNat::Value,/*]*/
        /*[2*/Eval<RowWidth<S>>: TNat::Reify,/*]*/
    {
        TNat::to_usize::<RowWidth<S>>()
    }
}
```

</div>

Inside `du_t3::program!` (as in `TableRegistry::row_byte_width` and `examples/tensor/src/ops.rs`), import or register cross-module `zfn`s with `use ... is zfn;` / `extern ... is zfn;` and write plain `::Value` and `:=` bounds; the macro generates the internal evaluation bounds for you.

### Pitfall 2: `E0311`: Associated Type May Not Live Long Enough on `&self` Methods

When a generic `&self` method returns a reference mentioning an unnormalized `zstruct` projection parameterized by a method generic `Ix` (for example `&[CellOf<ColLens::Spec<S, Focus<S, Ix>>>]`), `rustc` cannot prove `Spec: '_` automatically and reports `E0311`.

**Fix**: If the projected type is pure compile-time metadata with no borrowed fields, add `+ 'static` on the `zstruct` field declaration:

```rust
zstruct ColLens<S: TVec::Value<ColSpec::AsType>> {
    type Spec: ColSpec::Value + 'static;
    type Columns: crate::storage::Columns::Value<S = S>;
    fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
}
```

If the projected type genuinely borrows `'a`, name the lifetime explicitly (`pub fn get<'a>(&'a self) -> ... where Proj: 'a`).

### Pitfall 3: Nesting `lit!` Directly Before a Closing `>`

Bind `lit!` macros to short `type` aliases before passing them as the last argument of an outer generic (the `safe_idx!` macro in `examples/tensor/src/index.rs` exists for this reason):

```rust
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Mat = Shape2<Two, Three>;
```

### Pitfall 4: `IsDefEq` Between *Evaluated* Forms in `where` Clauses

`IsDefEq` already normalizes both sides under `HasEval`, so write the equality directly on the projection terms. Inside `du_t3::program!` (as in `examples/tensor/src/ops.rs`), you write `:=`, which lowers to `IsDefEq` in plain Rust:

<div class="dtt-flow" data-preset="interop" data-titles="examples/tensor/src/ops.rs (inside program!)|Plain-Rust equivalent (IsDefEq)" data-cols="1|1.05" data-legend="1:Shape equality (:= vs IsDefEq)|2:Cosize bounds">

```rust,pane-surface
du_t3::program! {
    pub fn add<NDims, LA, LB, BufA, BufB, BA, BB>(
        a: &Tensor<NDims, LA, BufA, BA>,
        b: &Tensor<NDims, LB, BufB, BB>,
    ) -> ContiguousTensor<TensorLayout::Shape<NDims, LA>>
    where
        /*[1*/TensorLayout::Shape<NDims, LA>
            := TensorLayout::Shape<NDims, LB>,/*]*/
        /*[2*/Size::Le<TensorLayout::Cosize<NDims, LA>, BufA>
            := TBool::True,
        Size::Le<TensorLayout::Cosize<NDims, LB>, BufB>
            := TBool::True,/*]*/
        // ...
}
```

```rust,pane-rust
pub fn add<NDims, LA, LB, BufA, BufB, BA, BB>(
    a: &Tensor<NDims, LA, BufA, BA>,
    b: &Tensor<NDims, LB, BufB, BB>,
) -> ContiguousTensor<TensorLayout::Shape<NDims, LA>>
where
    /*[1*/TensorLayout::Shape<NDims, LA>
        : IsDefEq<TensorLayout::Shape<NDims, LB>>,/*]*/
    /*[2*/Size::Le<TensorLayout::Cosize<NDims, LA>, BufA>
        : IsDefEq<TBool::True>,
    Size::Le<TensorLayout::Cosize<NDims, LB>, BufB>
        : IsDefEq<TBool::True>,/*]*/
    // plus lowered `::Expr` & `__CanCall` bounds
```

</div>

Two terms are definitionally equal iff they reduce to the same normal form. If `cargo du-t3 check-eq` reports `not equal`, one side is stuck (usually from a missing `::Expr`/`::Value` bound or a missing `extern` / `use ... is zfn`; see §1.9 and Pitfall 1).

### Pitfall 5: Bare `S::N` Inside an Inline `zstruct` Literal

A length-indexed `zstruct` literal like `LayoutSummary::Value<S::N> { ... }` can fail with `E0220: associated type N not found for S` even when `S: TVec::Value<T, N = NDims>` is in scope. Either bind the index as an explicit parameter (`MakeSummary<NDims: TNat::Value, S: TVec::Value<TNat::AsType, N = NDims>>`) or write the fully-qualified projection `<S as TVec::Intro<TNat::AsType>>::N` (used by `Contiguous<S>` and `SchemaLen<S>`).

### Pitfall 6: `cargo-du-t3` Toolchain or `GLIBC` Linker Errors

- Run `cargo du-t3 doctor` to check `rustc 1.99.1`, `rustc-dev`, and `rust-src`.
- On Linux with a non-system `cc` on `PATH`, reinstall with `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc`.

### Pitfall 7: `D: IsDefEq<T>` Directly on a `Value`-Typed Runtime Parameter

A runtime generic parameter bounded by `Dom::Value` already carries its
canonical normal-form equality. Adding `D: IsDefEq<TNat::Zero>` in plain Rust
demands a second, conflicting equality, and `rustc` reports `E0284` on the
`Value` bound instead of on the `IsDefEq` clause (caught by the driver's
`value_param_def_eq` diagnostic):

<div class="dtt-flow" data-preset="interop" data-titles="Inside program! (D := TNat::Zero)|Plain Rust (EqNat / specialized impl)|Rejected (D: IsDefEq<TNat::Zero>)" data-legend="1:Equality constraint on D|2:Avoids double __NF bound">

```rust,pane-surface
du_t3::program! {
    extern TNat::EqNat is zfn;

    impl<D: TNat::Value> Tx<D> {
        /// Auto-flips `D := TNat::Zero` cleanly.
        pub fn commit(self)
        where
            /*[1*/D := TNat::Zero,/*]*/
        {}
    }
}
```

```rust,pane-rust
// Option A: specialize the impl head.
impl Tx</*[2*/TNat::Zero/*]*/> {
    pub fn commit(self) {}
}

// Option B: gate via `EqNat` or flipped RHS.
impl<D: TNat::Value> Tx<D> {
    pub fn commit_eq(self)
    where
        /*[1*/TNat::EqNat<D, TNat::Zero>
            : IsDefEq<TBool::True>,/*]*/
    {}
}
```

```rust,pane-rust
// Rejected (E0284 / `value_param_def_eq`):
// `D: TNat::Value` already fixes `__NF = D`.
impl<D: TNat::Value> Tx<D> {
    pub fn commit(self)
    where
        /*[1*/D: IsDefEq<TNat::Zero>,/*]*/
    {}
}
```

</div>

For state that *changes* a type-level index (savepoint depth, connection phase, etc.), write a separate `impl` on the indexed form (`impl Tx<'a, M, TNat::Succ<D>>`); see [Runtime Interop](../02-language/runtime-and-dyn.md#7-runtime-typestate-handles-indexed-impls--equality-gates).

---

## 4. Stable `rustc` Error-Code Quick Reference

| `rustc` Code | DTT Meaning |
|---|---|
| **`E0046`** | Non-exhaustive `match` (missing constructor arm) or missing required `zstruct` item; `cargo-du-t3` re-anchors it on the `zfn` name (§1.1) |
| **`E0107`** | Wrong generic-argument count in a `match ... as ...` ascription (missing index, §1.2) |
| **`E0119`** | Duplicate `match` arm (non-determinism) |
| **`E0220`** | Associated type not found (bare `S::N` inside a literal, Pitfall 5) |
| **`E0271`** | False `IsDefEq`, GADT index mismatch (forged arm index refinement), wrong arm field bound, or normalization mismatch |
| **`E0275`** | Trait-solver recursion overflow (non-terminating recursion in plain `rustc`); `cargo-du-t3` usually reports a named `[dtt]` cycle instead (§1.4) |
| **`E0277`** | Type mismatch, unsatisfied `where` bound, unfilled `?name` hole, non-structural recursion trap (`BelowLookup`, §1.8), missing evaluation bound / `extern` or `use ... is zfn`, or closed-world `Sealed` violation |
| **`E0311`** | Unnormalized `zstruct` associated type missing `+ 'static` or `'a` outlives bound |
| **`E0521`** | Borrowed `'a` `zstruct` escaping its lifetime |
| **`E0599`** | Calling a non-dyn-compatible method through `&dyn Dom::AsDynTrait` |
| **`E0603`** | Attempting to access a domain's private seal trait across modules/crates |
