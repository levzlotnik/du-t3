# Reading Diagnostics & Troubleshooting

Every error you will encounter in `du-t3` comes from one of three clear layers:
1. **Macro syntax errors** (`error: du_t3::program!: ...`) — caught immediately during proc-macro expansion with exact token spans.
2. **Driver `[dtt]` diagnostics** (`error: [dtt] ...`) — proactive structural, termination, typed-hole, and normalized `IsDefEq` checks from `cargo-du-t3`.
3. **Plain `rustc` error codes** (`E0046`, `E0107`, `E0277`, `E0271`, `E0119`, `E0220`, `E0603`, `E0275`, `E0311`, `E0521`, `E0599`) — the underlying kernel obligations enforced even under plain stable `cargo check`.

This chapter collects the most common userspace errors alongside **before/after examples** so you can fix them in seconds. For the exhaustive tables backed by all 76 UI test fixtures, see [Type Theory Rosetta Stone & Error Maps](../05-internals/type-theory-and-errors.md).

---

## 1. Common `[dtt]` Diagnostics & Before/After Fixes

### 1.1 `missing_match_arm` (`rustc`: `E0046`)
- **Symptom**: `non-exhaustive match on Dom in MyFn: missing Ctor`.
- **Span anchoring**: under plain `rustc`, the missing-arm `E0046` lands on the internal `_match_0::Matcher` impl — noise. Under `cargo du-t3 check`, Phase 2A preempts the trait solver (`Compilation::Stop` before analysis) and re-anchors the `[dtt]` diagnostic **on the `zfn` name** with a paste-ready arm.
- **Fix**: Add the missing arm from the `= help:` note (or run `cargo du-t3 suggest-arms Dom`). If a GADT index makes the arm unreachable (like `VNil` when `N = TNat::Succ<K>`), mark it impossible with `=> !`:

```rust,compiles
match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
    VNil<T> => !,
    VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
}
```

### 1.2 `missing_atb` (`rustc`: `E0107` + `[dtt]`)
- **Symptom**: `[dtt] match on indexed domain TVec in MyFn must explicitly bind index N via N = ...` (plain `rustc` additionally reports `E0107: trait takes 2 generic arguments but 1 generic argument was supplied` on the ascription).
- **Before (rejected)**:
  ```rust,driver_error
  match V as TVec::Value<T> { /* missing `N: TNat::Value = V::N`! */ }
  ```
- **After (compiles)**:
  ```rust,compiles
  match V as TVec::Value<T, N: TNat::Value = V::N> { /* ... */ }
  ```
  Always include **both** the index bound (`: TNat::Value`) and the equality (`= V::N` or `= TNat::Succ<K>`). The driver's help line spells it out: ``write `TVec::Value<..., N = ...>` in the `match ... as ...` scrutinee type``.

### 1.3 `arm_bound_mismatch` (`rustc`: `E0271`)
- **Symptom**: A pattern field's declared bound disagrees with the constructor's parameter bound — or a forged ambient ATB refinement (`Tail: TVec::Value<T, N = TNat::Zero>` on a tail that really has length `Succ<K>`) is rejected at the evaluation site with `E0271` (never `E0276`).
- **Before (rejected)**:
  ```rust,does_not_compile
  match N {
      TNat::Zero => TNat::Zero,
      TNat::Succ<K: TBool::Value> => TNat::Zero, // the ctor declares `K: TNat::Value`, not `TBool::Value`
  }
  ```
- **After (compiles)**: Match the constructor's parameter bound (`K: TNat::Value`). You *can* narrow a polymorphic `OfType<Dom::AsType>` field to a concrete domain bound, add `+ 'static` (`Head: ColSpec::Value + 'static`), or refine an ATB index against an ambient capture (`Tail: TVec::Value<ColSpec::AsType, N = K>`).

### 1.4 `non_termination` (`rustc`: `E0275` at call sites)
- **Symptom**: `[dtt] potential non-termination in Loop: recursive call cycle has no strictly decreasing structural parameter`.
- **Before (rejected by SCT)**:
  ```rust,driver_error
  zfn BadRec<N: TNat::Value>: TNat::Value {
      match N {
          TNat::Zero => TNat::Zero,
          TNat::Succ<K: TNat::Value> => BadRec<N>, // passed `N` instead of `K`!
      }
  }
  ```
- **After (compiles)**: Pass the pattern-unpacked predecessor `K` (`BadRec<K>`), which is strictly smaller than `N`.
- **Mutual cycles**: the Lee–Jones–Ben-Amram Size-Change Termination pass also catches cross-`zfn` cycles and **preempts the plain-`rustc` `E0275` overflow** with a named cycle — one diagnostic per function in the loop:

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
- **Symptom**: the body's normal form does not inhabit the declared return domain, or a `let` binding's declared color/type disagrees with its RHS.
- **Before (rejected)** — returning a `TNat` term from a `TBool::Value` function:
  ```rust,does_not_compile
  du_t3::program! {
      use zfn TNat::Add;
      zfn BadReturn<N: TNat::Value>: TBool::Value {
          TNat::Add<N, N>
      }
  }
  ```
  Plain `rustc` drowns you in closed-world noise (`E0277`: `` `<Evaluator as Add__CanCall<N, N>>::__Dtt_Out` cannot implement the `Sealed` trait of the `TBool` domain` `` + `TBool::Elim` not implemented). The driver's non-vacuous direct return check preempts it with one clean line:
  ```text
  error: [dtt] return expression `du_t3::std::TNat::Add<N, N>` in `BadReturn` does not satisfy `du_t3::std::TBool::Value` (found `du_t3::std::TNat::AsType`)
  ```
- **Let-bound variant** (blessed snapshot shape):
  ```text
  error: [dtt] let binding `S` in `BadLetRecursive` expects `Mode::Value`, but `Double<N>` has type `Nat::AsType`
    --> tests/ui/bad_let_bound_recursive_preemption.rs:15:13
     |
  15 |             let S: Mode::Value = Double<N>;
     |             ^^^
  ```
- **After (compiles)**: return a term of the declared domain — `match B { TBool::True => X, TBool::False => Y }` — and give every `let` binding a type in the **color the compute block evaluates in** (`Dom::Value` for surface bindings).

### 1.6 `assert_eq_mismatch` (`rustc`: `E0271` / `E0277` on `IsDefEq`)
- **Symptom**: `[dtt] definitional equality failed: expected ..., found ...`.
- **Debug recipe**: run `cargo du-t3 check-eq "<lhs>" "<rhs>"` (or `cargo du-t3 eval` on each side). If one side fails to reduce and stays stuck as `MyFn<...>`, check that every argument satisfies `MyFn`'s domain bounds and `where` clauses. The driver note adds: ``the normalized LHS and RHS under `HasEval::__NF` are not equal``.

### 1.7 `incomplete_struct_literal` (`rustc`: `E0046`)
- **Symptom**: `incomplete Config literal in MyFn: missing const MAX_RETRIES`.
- **Fix**: Provide every non-defaulted `type`, `const`, and `fn` item declared on `zstruct Config`.

### 1.8 `non_structural_recursion` — the `below` Course-of-Values Trap (`rustc`: `E0277`)
- **Symptom**: growing recursion (`Succ<K> => Grow<Succ<Succ<K>>>`) lowers through the domain's `below` module and is rejected **at definition time** with zero call sites:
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
- Under `cargo du-t3 check` the emitter adds the classification note ``[dtt] non-structural recursive call rejected by course-of-values `below` ``.
- **Fix**: recurse on a pattern-bound field (`Grow<K>`), or express the genuine course-of-values step through `below`'s `BRecOn` / `BRecMatcher` / `BRecStep` primitives with `Dtt::BelowLookup` discharging only real sub-terms.

### 1.9 Missing `use zfn` Import — Unthreaded External Calls
- **Symptom**: a qualified-path call to an external `zfn` (`TNat::Add<N, N>`) **without** the kind-tagged import produces a wall of plain-`rustc` errors instead of one clean diagnostic:
  ```text
  error[E0277]: `<N as Elim>::Rec<Matcher<N>>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
  error[E0277]: `<<N as HasEval>::__NF as Elim>::Rec<Matcher<<N as HasEval>::__NF>>` does not satisfy `HasEval`: ...
  ```
  The qualified path alone does **not** thread the call through the `Dtt::CanCompute` / `__CanCall` evaluation cascade, so the body falls back to the raw `Elim::Rec<Matcher<...>>` path that has no normal form.
- **Fix**: add the import inside the same `program!` block:
  ```rust,compiles
  du_t3::program! {
      use zfn TNat::Add as _;   // keeps the qualified path `TNat::Add<A, B>`

      zfn WithImport<N: TNat::Value>: TNat::Value {
          TNat::Add<N, N>
      }
  }
  ```
  (Or `use zfn TNat::Add;` to also bind the bare name `Add` plus `Add__CanCall`, `Add__LocalEval`, and `Add__Lambda`.) Same-block `zfn`s, `decl zfn` `Sig::App` applications, and `zstruct` projections resolve automatically via the `DomainIndexTable` — only *external* `zfn`s need the import.

---

## 2. Plain-`rustc` `on_unimplemented` Message Quick Reference

The kernel and the macro emitter attach `#[diagnostic::on_unimplemented]` messages so even a bare `cargo check` explains the DTT failure. The most common ones:

| Trait / carrier | Message | Typical cause |
|---|---|---|
| `HasEval` | `` `{Self}` does not satisfy `HasEval`: this expression has no normal form (`__NF`) `` | Unfilled `?name` hole (the note points at `cargo du-t3 list-holes` / `fill-holes`), un-imported `zfn` call (§1.9), or a stuck projection |
| `IsDefEq<Rhs>` | `` `{Self}` is not definitionally equal to `{Rhs}`: `IsDefEq` failed after normalization under `HasEval` `` | A `where`-clause shape equality that does not reduce (check both sides with `eval`) |
| `Type` | `` `{Self}` does not satisfy `Type`: this expression is not a type former `` | Using a term where a type is required |
| `InferType` | `` `{Self}` does not satisfy `InferType`: this expression carries no inferable type `` | A hole or un-imported call in a type position |
| `Normalizes` | `` `{Self}` does not satisfy `Normalizes`: this expression does not infer a type stable under evaluation `` | Non-idempotent or untyped intermediate |
| `OfType<T>` | `` `{Self}` does not satisfy `OfType`: the inferred type of this expression is not the target type `` | A `Head`-style `OfType<T>` result used where the concrete domain was required |
| `Dom::Value` | `` `{Self}` does not satisfy `Dom::Value`: not a computable `Dom` term `` (zenum; `record term` for `zstruct`, `Pi term` for `decl zfn`) | An external type trying to inhabit a domain's value color |
| `Sealed` | `` `{Self}` cannot implement the `Sealed` trait of the `Dom` domain: DTT domains are closed to external implementors `` | Rogue `impl` of a domain trait outside `program!` (closed-world violation) |
| `Fn__CanCall` | `cannot evaluate `Fn<...>`` / `` `{Self}` does not satisfy `Fn__CanCall` `` | Missing cascade bound; the note adds "this failure can also be a return-type/domain mismatch" |
| `_Let_d` / `Block__CanCall` | `cannot evaluate the `let` bindings of this compute block (frontier layer `_Let_d`)` / `cannot evaluate compute block` | A `let` RHS whose type is not in the block's evaluation color |
| `Arm<Ctor>__CanCall` / `Match__CanCall` | `cannot evaluate match arm `Ctor`` / `cannot evaluate nested `match`` | An arm body that does not inhabit the motive, or a nested match without an ascription |
| `_ReturnCheck` | `the body of this function does not satisfy the declared return bound (`_ReturnCheck`)` | Direct (non-`match`) body whose normal form misses the return domain (§1.5) |
| `Dtt::BelowLookup` | `` `{Target}` is not a structurally smaller sub-term available in `{Self}` `` | Growing/non-structural recursion (§1.8) |

---

## 3. Subtle Rust & Trait-Solver Pitfalls

### Pitfall 1 — Reifying a `zfn` Call Over an Abstract Generic in Plain Rust Code

Outside `du_t3::program!`, projecting a computed `TNat` into a runtime `usize` needs **both** the `::Expr` call bound and the reification bound (or place the `fn`/`impl` inside `du_t3::program!` with `use zfn RowWidth;` and write `RowWidth<S>: TNat::Value`, which is lowered automatically):

```rust,does_not_compile
pub fn bad_width<S: TVec::Value<ColSpec::AsType>>() -> usize {
    TNat::to_usize::<RowWidth<S>>() // missing `RowWidth<S>: TNat::Expr` and `Reify`!
}
```

```rust,compiles
pub fn row_width<S: TVec::Value<ColSpec::AsType>>() -> usize
where
    RowWidth<S>: TNat::Expr,
    Eval<RowWidth<S>>: TNat::Reify,
{
    TNat::to_usize::<RowWidth<S>>()
}
```

Inside `du_t3::program!` (the `TableRegistry::row_byte_width` and `examples/tensor/src/ops.rs` idiom), import cross-module `zfn`s with `use zfn ...;` and write plain `::Value` + `:=` bounds — the compiler synthesizes the internal `__CanCall` cascade automatically so you never write `Dtt::Evaluator:` bounds by hand.

### Pitfall 2 — `E0311`: Associated Type May Not Live Long Enough on `&self` Methods

When a generic `&self` method returns a reference mentioning an unnormalized `zstruct` projection parameterized by a method generic `Ix` (for example `&[CellOf<ColLens::Spec<S, Focus<S, Ix>>>]`), `rustc` cannot prove `Spec: '_` automatically and reports `E0311`.

**Fix**: If the projected type is pure compile-time metadata with no borrowed fields, add `+ 'static` on the `zstruct` field declaration:

```rust,compiles
zstruct ColLens<S: TVec::Value<ColSpec::AsType>> {
    type Spec: ColSpec::Value + 'static;
    type Columns: crate::storage::Columns::Value<S = S>;
    fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
}
```

If the projected type genuinely borrows a lifetime `'a`, name the borrow lifetime explicitly (`pub fn get<'a>(&'a self) -> ... where Proj: 'a`).

### Pitfall 3 — Nesting `lit!` Directly Before a Closing `>`

Bind `lit!` macros to short `type` aliases before passing them as the last argument of an outer generic (the `safe_idx!` macro in `examples/tensor/src/index.rs` exists precisely to dodge this):

```rust,compiles
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);
type Mat = Shape2<Two, Three>;
```

### Pitfall 4 — `IsDefEq` Between *Evaluated* Forms in `where` Clauses

`IsDefEq` already normalizes both sides under `HasEval`, so write the equality directly on the projection terms — never on unevaluated wrappers. The `examples/tensor/src/ops.rs` kernels do exactly this:

```rust,compiles
pub fn add<NDims, LA, LB, ...>(a: &Tensor<NDims, LA, ...>, b: &Tensor<NDims, LB, ...>) -> ...
where
    TensorLayout::Shape<NDims, LA>: IsDefEq<TensorLayout::Shape<NDims, LB>>,
    RowExtent<LA>: IsDefEq<R>,
    // ...
```

Two terms are definitionally equal iff their `__NF`s are identical — if `check-eq` says `not equal`, one side is stuck (usually a missing `__CanCall`/`Value` bound on an argument, §1.9 / Pitfall 1).

### Pitfall 5 — Bare `S::N` Inside an Inline `zstruct` Literal

A length-indexed `zstruct` literal like `LayoutSummary::Value<S::N> { ... }` can fail with `E0220: associated type N not found for S` even when `S: TVec::Value<T, N = NDims>` is in scope. Either bind the index as an explicit parameter (`MakeSummary<NDims: TNat::Value, S: TVec::Value<TNat::AsType, N = NDims>>`) or use the fully-qualified projection `<S as TVec::Intro<TNat::AsType>>::N` (the idiom behind `Contiguous<S>` and `SchemaLen<S>`).

### Pitfall 6 — `cargo-du-t3` Toolchain or `GLIBC` Linker Errors

- Run `cargo du-t3 doctor` to verify `rustc 1.99.1`, `rustc-dev`, and `rust-src`.
- On Linux with a non-system `cc` on `PATH`, reinstall with `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc`.

### Pitfall 7 — `D: IsDefEq<T>` Directly on a `Value`-Typed Runtime Parameter

A runtime generic parameter bounded by `Dom::Value` already carries its
canonical normal-form equality. Adding `D: IsDefEq<TNat::Zero>` in plain Rust
demands a second, conflicting equality, and rustc reports `E0284` on the
`Value` bound instead of on the `IsDefEq` clause (preempted by the driver's
`value_param_def_eq` diagnostic):

```rust,does_not_compile
pub fn commit(self)
where
    D: IsDefEq<TNat::Zero>,
{
}
```

Use one of these clean userspace forms instead:

```rust,compiles
du_t3::program! {
    use zfn TNat::EqNat as _;

    impl<D: TNat::Value> Tx<D> {
        /// Inside `du_t3::program!`, `:=` auto-flips `D := TNat::Zero` cleanly
        /// (or gate with `TNat::EqNat<D, TNat::Zero> := TBool::True`).
        pub fn commit(self)
        where
            D := TNat::Zero,
        {
        }
    }
}
```

Outside `du_t3::program!`, either specialize the `impl` head (`impl Tx<TNat::Zero>`),
flip to `TNat::Zero: IsDefEq<D>` when the RHS is concrete/an expression, or gate
with `TNat::EqNat<D, TNat::Zero>: IsDefEq<TBool::True>`. For state that *changes*
a type-level index (savepoint depth, connection phase, etc.), use a separate impl
on the indexed form (`impl Tx<'a, M, TNat::Succ<D>>`) — see
[Runtime Interop](../02-language/runtime-and-dyn.md#7-runtime-typestate-handles-indexed-impls--equality-gates).

---

## 4. Stable `rustc` Error-Code Quick Reference

| `rustc` Code | DTT Meaning |
|---|---|
| **`E0046`** | Non-exhaustive `match` (missing constructor arm) or missing required `zstruct` item; the driver re-anchors it on the `zfn` name (§1.1) |
| **`E0107`** | Wrong generic-argument count in a `match ... as ...` ascription (missing index, §1.2) |
| **`E0119`** | Duplicate `match` arm (non-determinism: conflicting `HasEval` / `ArmCheck` impls) |
| **`E0220`** | Associated type not found (bare `S::N` inside a literal, Pitfall 5) |
| **`E0271`** | False `IsDefEq`, GADT index mismatch (forged arm ATB refinement), wrong arm field bound, or `__NF` normalization mismatch |
| **`E0275`** | Trait-solver recursion overflow (non-terminating recursion in plain `rustc`); the driver's SCT pass usually preempts it with a named `[dtt]` cycle (§1.4) |
| **`E0277`** | Type mismatch, unsatisfied `where` bound, unfilled `?name` hole, non-structural recursion trap (`BelowLookup`, §1.8), missing `__CanCall` bound, or closed-world `Sealed` violation |
| **`E0311`** | Unnormalized `zstruct` associated type missing `+ 'static` or `'a` outlives bound |
| **`E0521`** | Borrowed `'a` `zstruct` escaping its lifetime |
| **`E0599`** | Calling a non-dyn-compatible method through `&dyn Dom::AsDynTrait` |
| **`E0603`** | Attempting to access private `Dom::formation::seal::Sealed` across modules/crates |