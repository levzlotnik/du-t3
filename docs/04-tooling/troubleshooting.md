# Reading Diagnostics & Troubleshooting

Every error you will encounter in `du-t3` comes from one of three clear layers:
1. **Macro syntax errors** (`error: du_t3::program!: ...`) — caught immediately during proc-macro expansion with exact token spans.
2. **Driver `[dtt]` diagnostics** (`error: [dtt] ...`) — proactive structural, termination, typed-hole, and normalized `IsDefEq` checks from `cargo-du-t3`.
3. **Plain `rustc` error codes** (`E0046`, `E0277`, `E0271`, `E0119`, `E0603`, `E0275`, `E0311`, `E0521`, `E0599`) — the underlying kernel obligations enforced even under plain stable `cargo check`.

This chapter collects the most common userspace errors alongside **before/after examples** so you can fix them in seconds. For the exhaustive tables backed by all 58 UI test fixtures, see [Type Theory Rosetta Stone & Error Maps](../05-internals/type-theory-and-errors.md).

---

## 1. Common `[dtt]` Diagnostics & Before/After Fixes

### 1.1 `missing_match_arm` (`rustc`: `E0046`)
- **Symptom**: `non-exhaustive match on Dom in MyFn: missing Ctor`.
- **Fix**: Add the missing arm from the `= help:` note (or run `cargo du-t3 suggest-arms Dom`). If a GADT index makes the arm unreachable (like `VNil` when `N = TNat::Succ<K>`), mark it impossible with `=> !`:

```rust,compiles
match V as TVec::AsTrait<T, N: TNat::AsTrait = TNat::Succ<K>> {
    TVec::VNil<T> => !,
    TVec::VCons<T, M: TNat::AsTrait, Head: TypeCheck<T>, Tail: TVec::AsTrait<T, N = M>> => Head,
}
```

### 1.2 `missing_atb` (`rustc`: `E0277` / `E0271`)
- **Symptom**: `match on indexed domain TVec in MyFn must explicitly bind index N via N = ...`.
- **Before (rejected)**:
  ```rust,driver_error
  match V as TVec::AsTrait<T> { /* missing `N: TNat::AsTrait = V::N`! */ }
  ```
- **After (compiles)**:
  ```rust,compiles
  match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> { /* ... */ }
  ```
  Always include **both** the index bound (`: TNat::AsTrait`) and the equality (`= V::N` or `= TNat::Succ<K>`).

### 1.3 `arm_bound_mismatch` (`rustc`: `E0271` / `E0276`)
- **Symptom**: A pattern field's declared bound disagrees with the constructor's parameter bound.
- **Before (rejected)**:
  ```rust,does_not_compile
  match N {
      TNat::Zero => TNat::Zero,
      TNat::Succ<K: Mode::AsTrait> => TNat::Zero, // expected `TNat::AsTrait`, not `Mode::AsTrait`
  }
  ```
- **After (compiles)**: Match the constructor's parameter bound (`K: TNat::AsTrait`). You *can* narrow a polymorphic `TypeCheck<Dom::AsType>` field to `Dom::AsTrait`, add `+ 'static` (`Head: ColSpec::AsTrait + 'static`), or refine an ATB index against an ambient capture (`Tail: TVec::AsTrait<ColSpec::AsType, N = K>`).

### 1.4 `non_termination` (`rustc`: `E0275` at call sites)
- **Symptom**: `potential non-termination in Loop: recursive call cycle has no strictly decreasing structural parameter`.
- **Before (rejected by SCT)**:
  ```rust,driver_error
  zfn BadRec<N: TNat::AsTrait>: TNat::AsTrait {
      match N {
          TNat::Zero => TNat::Zero,
          TNat::Succ<K: TNat::AsTrait> => BadRec::Call<N>, // passed `N` instead of `K`!
      }
  }
  ```
- **After (compiles)**: Pass the pattern-unpacked predecessor `K` (`BadRec::Call<K>`), which is strictly smaller than `N`.

### 1.5 `return_type_mismatch` / `let_bound_mismatch` — The `TypeCheck<T>` vs. `Dom::AsTrait` Trap
- **Symptom**: Expected `TNat::AsTrait`, found `TypeCheck<TNat::AsType>` (e.g., when returning `TBool::If::Call<...>`, `TPair::Fst::Call<...>`, or `TVec::Head::Call<...>`).
- **Before (rejected)**:
  ```rust,does_not_compile
  zfn BadMax<B: TBool::AsTrait, X: TNat::AsTrait, Y: TNat::AsTrait>: TNat::AsTrait {
      TBool::If::Call<TNat::AsType, B, X, Y> // returns `TypeCheck<TNat::AsType>`, weaker than `TNat::AsTrait`!
  }
  ```
- **After (compiles)**: `match B` directly when returning a domain `AsTrait`:
  ```rust,compiles
  zfn GoodMax<B: TBool::AsTrait, X: TNat::AsTrait, Y: TNat::AsTrait>: TNat::AsTrait {
      match B {
          TBool::True => X,
          TBool::False => Y,
      }
  }
  ```

### 1.6 `assert_eq_mismatch` (`rustc`: `E0271` on `IsDefEq`)
- **Symptom**: `definitional equality failed: expected ..., found ...`.
- **Debug recipe**: Run `cargo du-t3 check-eq "<lhs>" "<rhs>"` (or `cargo du-t3 eval` on each side). If one side fails to reduce and stays stuck as `MyFn::Call<...>`, check that every argument satisfies `MyFn`'s domain bounds and `where` clauses.

### 1.7 `incomplete_struct_literal` (`rustc`: `E0046`)
- **Symptom**: `incomplete Config literal in MyFn: missing const MAX_RETRIES`.
- **Fix**: Provide every non-defaulted `type`, `const`, and `fn` item declared on `zstruct Config`.

---

## 2. Subtle Rust & Trait-Solver Pitfalls

### Pitfall 1 — Missing `(): Fn::CanCall<...>` in Generic Plain Rust Code

Outside `du_t3::program!`, calling `MyFn::Call<S>` over an **abstract generic `S`** requires `(): MyFn::CanCall<S>` in the Rust `where` clause:

```rust,does_not_compile
pub fn bad_width<S: TVec::AsTrait<ColSpec::AsType>>() -> usize {
    TNat::to_usize::<RowWidth::Call<S>>() // missing `(): RowWidth::CanCall<S>` and `Reify`!
}
```

```rust,compiles
pub fn row_width<S: TVec::AsTrait<ColSpec::AsType>>() -> usize
where
    (): RowWidth::CanCall<S>,
    RowWidth::Call<S>: TNat::Reify,
{
    TNat::to_usize::<RowWidth::Call<S>>()
}
```

### Pitfall 2 — `E0311`: Associated Type May Not Live Long Enough on `&self` Methods

When a generic `&self` method returns a reference mentioning an unnormalized `zstruct` projection parameterized by a method generic `Ix` (for example `&[CellOf<ColLens::Spec<S, Focus::Call<S, Ix>>>]`), `rustc` cannot prove `Spec: '_` automatically and reports `E0311`.

**Fix**: If the projected type is pure compile-time metadata with no borrowed fields, add `+ 'static` on the `zstruct` field declaration:

```rust,compiles
zstruct ColLens<S: TVec::AsTrait<ColSpec::AsType>> {
    type Spec: ColSpec::AsTrait + 'static;
    type Columns: crate::storage::Columns::AsTrait<S = S>;
    fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
}
```

If the projected type genuinely borrows a lifetime `'a`, name the borrow lifetime explicitly (`pub fn get<'a>(&'a self) -> ... where Proj: 'a`).

### Pitfall 3 — Nesting `lit!` Directly Before a Closing `>`

Bind `lit!` macros to short `type` aliases before passing them as the last argument of an outer generic:

```rust,compiles
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Mat = Shape2<Two, Three>;
```

### Pitfall 4 — `App` vs. `Call` Inside `IsDefEq` `where` Clauses

Prefer **`Fn::App<...>`** (unevaluated) inside generic `where` clauses comparing two computations:

```rust,compiles
pub fn reshape<S1, S2>(buf: Vec<f32>) -> Vec<f32>
where
    S1: TList::AsTrait<TNat::AsType>,
    S2: TList::AsTrait<TNat::AsType>,
    Numel::App<S1>: IsDefEq<Numel::App<S2>>,
{
    buf
}
```

### Pitfall 5 — `cargo-du-t3` Toolchain or `GLIBC` Linker Errors

- Run `cargo du-t3 doctor` to verify `rustc 1.99.1`, `rustc-dev`, and `rust-src`.
- On Linux with a non-system `cc` on `PATH`, reinstall with `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc`.

---

## 3. Stable `rustc` Error-Code Quick Reference

| `rustc` Code | DTT Meaning |
|---|---|
| **`E0046`** | Non-exhaustive `match` (missing constructor arm) or missing required `zstruct` item |
| **`E0119`** | Duplicate `match` arm (non-determinism) |
| **`E0271`** | False `IsDefEq`, GADT index mismatch (`VNil` passed to `Head`), or wrong arm field bound |
| **`E0277`** | Type mismatch, unsatisfied `where` bound, unfilled `?name` hole, or rogue `Gate` impl |
| **`E0275`** | Trait-solver recursion overflow (non-terminating recursion in plain `rustc`) |
| **`E0311`** | Unnormalized `zstruct` associated type missing `+ 'static` or `'a` outlives bound |
| **`E0521`** | Borrowed `'a` `zstruct` escaping its lifetime |
| **`E0599`** | Calling a non-dyn-compatible method through `&dyn Dom::AsDynTrait` |
| **`E0603`** | Attempting to access private `Dom::formation::seal::Sealed` across modules/crates |
