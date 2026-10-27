# T5 — The `decl zfn` emitter (the coord-scheme Pi formation)

**Depends on:** T4. **Writes:** `crates/dtt-macros/src/{syntax/decl_zfn.rs (extend),
parse/decl_zfn.rs, analyze/level_fold.rs, analyze/telescope.rs (extend),
plan/decl_zfn.rs, emit/decl_zfn.rs, emit/shared.rs (extend), convention.rs (extend)}`;
`crates/dtt-corpus/` (`decl zfn ListBinOp` use case).

## Canon (read first)

- `tmp/probe-16/pos.rs` — **the golden**: the ListBinOp module (formation, phantom
  `TypeMotive`, decl `TypeFamily`, `TypeMotiveDomain`, `Interface`, `Lambda`, `Apply`).
- `some_thoughts.md` — the argument parse rules (THE level-fold spec) and the Pi formation.
- `full_project.md` §Background (the coord-scheme principles).
- `FINDINGS.md` §7e (the p16 rulings), §1 (the reflexive blanket), §9 laws 8, 18, 19.

## Spec

### Surface

`decl zfn {Name}<{telescope}>: {codomain};` — codomain is an `AsTrait` path or the
`A = B` sugar (desugar to `Eq::AsTrait` coords here; the Eq sugar itself is T7's polish).
Worked fixture: `decl zfn ListBinOp<U: Univ, T: Type<U>, L1: List::AsTrait<U = U, T = T>,
L2: List::AsTrait<U = U, T = T>>: List::AsTrait<U = U, T = T>;`

### Analysis

**`analyze/level_fold.rs` — the level fold, SYNTACTIC ONLY, never normalized:**

- Parse rules (from `some_thoughts.md`, verbatim semantics):
  - `x: Univ` → contributes `x`
  - `x: Type<W>` → contributes `W` (the COORD rule — type binders are coordinates here;
    the old bound-binder `Succ<W>` rule is DEAD, do not emit it)
  - `x: D::AsTrait<Arg1 = Val1, ...>` → contributes `OfType<D::AsType<Val1, ...>>`
  - `: TypeCheck<Expr>` (as a term arg bound) → contributes `OfType<Expr>`
  - anything else → skip
  - the return type: `D::AsTrait<..>` → `OfType<D::AsType<..>>`; `A = B` → the Prop tier
    (no level contribution)
- Dedup identical expressions, fold the list into the `Max`/`Succ` tree.
- **Bounds per surviving node** (law 3): every surviving `Max<A, B>` node → `B: LMax<A>`;
  every `Succ<W>` node → `W: LSucc`; the mixed two-bound form (`V: LMax<U>` **plus assumed**
  `Max<U, V>: LSucc`) when normalization keeps a Max node under a Succ. For ListBinOp the
  fold collapses to a single `U` node — **zero bounds, zero `LSucc` anywhere**.
- Unit-test this function against: the ListBinOp telescope (expected tree
  `Max<U, OfType<List::AsType<U, T>>>`), the p14 mixed telescope (expected two bounds),
  a `Type<W>`-heavy telescope (expected `Succ` bound).

### Plan + emission (per the golden, exactly)

- `formation`: `Domain<U, T>` record (the term-arg telescope as ATBs),
  `AsType<U: Univ, T: Type<U>>` with
  `impl Type<InU<U, T>> for AsType<U, T>` + `InferUniv { Univ = InU<U, T> }`
  — the RAW alias `pub type InU<U, T> = Max<U, OfType<List::AsType<U, T>>>;`
  (inert; rustc reduces it via the reflexive blanket — NEVER pre-normalize),
  `Gate`/`sealed`, `AsTrait: Gate + TypeCheck<AsType<Self::U, Self::T>>` with
  `{U, T, M}` ATBs and
  `Compute<Input: TypeMotiveDomain<Self::U, Self::T, Self::M>>: {codomain}`.
- Root: the phantom `pub trait TypeMotive {}` (open);
  `pub trait TypeFamily<U, T, Input: Domain<U, T>> { type Out: {codomain}; }`;
  `pub trait TypeMotiveDomain<U, T, M: TypeMotive>: Domain<U, T> + Sized { type TypeInd:
  TypeFamily<U, T, Self>; }` (**the `+ Sized` is law 19 — mandatory**).
- `intro`: `Interface` (mirroring AsTrait: `{U, T, M}` + `Compute`), `Lambda<I>` with
  `InferType { Univ = InU<I::U, I::T>; Type = AsType<I::U, I::T> }` and the `AsTrait`
  blanket (forwarding `Compute`) — **zero where-clauses on either** (the p14 bound is dead
  under the coord scheme; if rustc demands one, STOP and report — that's a finding).
- Root: `pub type Apply<F, Input> = <F as AsTrait>::Compute<Input>;`.

### Corpus

`decl zfn ListBinOp` via the macro, compiled against the corpus's `List` (from T4).
Teeth: the formation positives from probe-16 — `AsType<L0, TInt>: Type<InU<..>>`,
the `U = L2` cap-relocation positive (`AsType<L2, T_L2>: Type<L2>` with a locally minted
L2-level base type), monomorphism E0271 (→ trybuild fixture).

## Acceptance

- `cargo build`/`cargo test` green; `level_fold` unit tests pass (the three cases).
- Emitted ListBinOp compiles; formation teeth pass; trybuild monomorphism fixture fires.
- Structural golden vs probe-16's ListBinOp module (same mechanism as T3).
- **A grep assertion in the golden test: no `LSucc` bound appears in the emitted
  ListBinOp tokens.**
- `tmp/` untouched.

## Report

The fold unit-test matrix; golden inventory diff; bounds ledger (expected: empty);
deviations.
