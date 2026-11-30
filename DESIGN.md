# Design — Dependent Type Theory on Rust's Trait Solver

## 1. Core Architecture

**Rustc itself is the kernel.** The `dtt!` proc-macro lowers surface syntax
(`zenum`, `zstruct`, `decl zfn`, `zfn`, `zfn as Sig`) into Rust modules,
traits, and impls arranged so that rustc's trait solver performs all type
checking, normalization, exhaustiveness, closure/sealing, and determinism
checks. No separate type checker exists or will be written.

### Guiding design choices

- **Universe-free, definitional equality only.** Rust trait bounds encode
  definitional equality (`AssertEq<Rhs>` via reflexive impl), not propositional
  equality. Accordingly, there is no `Prop`, no `Eq` domain, no `Univ`
  hierarchy, and no `theorem`/`proof` syntax — only `Type`, `InferType`,
  `TypeCheck<T>`, and `AssertEq<Rhs>`.
- **One uniform domain contract.** Every domain — `dtt::Unit`, `zenum`,
  `zstruct`, and `decl zfn` — lowers into the exact same module shape
  (`formation`, `intro`, `elim`, `conv`, plus `AsTrait` carrying
  `TypeCheck<AsType<...>>`). Both `dtt-macros` and the future `dtt-driver`
  target this single shape.
- **Purely local, syntactic macro lowering.** `dtt!` expands each item without
  consulting any other item's AST (verified by split `dtt!` blocks and
  cross-crate definitions). Name resolution rides `use super::*;` chains and
  `dtt::prelude::*`.
- **Generic `Type` parameters on telescopes.** All `: Type` parameters live in
  the generic parameter lists of `AsType`, `AsTrait`, `Motive`, `Matcher`,
  `HasElim`, `Domain`, `Eval`, `Capture`, and `ComputeBlock` (never as
  associated types on `Domain`), ensuring recursive polymorphic functions check
  at fixed element types without solver overflow (`E0275`).

---

## 2. The Kernel (`crates/dtt`)

Zero dependencies, hand-written, never macro-emitted:

- `pub trait Type {}` — open sort of types.
- `pub trait InferType { type Type: Type; }` — inference judgement.
- `pub trait TypeCheck<T: Type>: InferType<Type = T> {}` + blanket
  `impl<Term: InferType> TypeCheck<Term::Type> for Term {}` — checking
  judgement.
- `pub trait AssertEq<Rhs> {}` + reflexive blanket
  `impl<T> AssertEq<T> for T {}` — definitional equality.
- `pub mod Unit` — full expanded `zenum Unit { Tt }` domain (no bare-struct
  special case), used as the motive of match-exhaustiveness witnesses.
- `pub mod Dtt` — self-hosted meta-domain (`MetaKind`, `Meta`, `IsDtt<Kind>`,
  `IsDttTerm<Kind>`) for O(1) cross-crate discovery in `dtt-driver`.
- `pub mod prelude` — re-exports `AssertEq`, `Dtt`, `InferType`, `Type`,
  `TypeCheck`, and `Unit`.

---

## 3. Uniform Domain Contract

Every domain module `pub mod Dom` begins with `use super::*;` and exposes:

| Submodule / item | Role |
|---|---|
| `formation` | Private `pub(super) mod seal { pub trait Sealed {} }`, `pub trait Gate: seal::Sealed {}` (kept inside `formation`, never re-exported at domain root), type former `pub struct AsType<TArgs...>`, `impl Type`, and `Dtt::Meta::Interface` + `Dtt::IsDtt<Kind>` registrations. Re-exported: `AsType`. |
| `intro` | Canonical introductions implementing `seal::Sealed`, `formation::Gate`, `Dtt::IsDttTerm<Kind>`, and `InferType<Type = AsType<...>>`. |
| `elim` | Compressed 2-trait elimination: `Motive<TArgs...>` (`type At<P: HasElim<TArgs...>>: Type;`), `Matcher<TArgs...>` (`type Motive: Motive<TArgs...>;` plus inlined constructor GAT arms, fields first then `IH_{field}`), and `HasElim<TArgs...>: Sized` (`type Elim<M: Matcher<TArgs...>>: TypeCheck<...>;`). Re-exported: `Motive`, `Matcher`, `HasElim`. |
| `AsTrait<TArgs...>` | **AsTrait supertrait axiom**: always carries `formation::Gate + TypeCheck<AsType<TArgs...>> + HasElim<TArgs...> + Dtt::IsDttTerm<Kind>`. |
| `conv` | `HasElim<TArgs...>` impls on each canonical introduction reducing `Elim<M>` to the matching `M::{Ctor}` GAT. |

### 3.1 `zenum`

```text
zenum List<T: Type> {
    Nil<T>,
    Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
}
```

- `intro` defines one struct per constructor (`Nil<T>`, `Cons<T, Head, Tail>`).
- `Matcher<T>` carries one GAT arm per constructor with all fields first, then
  one `IH_{field}: TypeCheck<<Self::Motive as Motive<T>>::At<field>>` per
  recursive field (exact order matched by `conv`).
- `AsTrait<T>` has a blanket impl for all `Term: Gate + TypeCheck<AsType<T>> + HasElim<T>`.

### 3.2 `zstruct`

```text
zstruct Config {
    type Tag: Mode::AsTrait;
    const MAX_RETRIES: usize;
    fn label() -> &'static str;
}
```

- `intro` defines `pub trait Interface<TArgs...>` (carrying the `type`,
  `const`, and `fn` items) and `pub struct Data<TArgs..., I: Interface<TArgs...>>`.
- `AsTrait<TArgs...>` re-declares the record items and implements them on
  `Data<TArgs..., I>` by forwarding through `I::`.
- Top-level type-field projection aliases are emitted at module root:
  `pub type Tag<D: AsTrait> = <D as AsTrait>::Tag;`.
- Runtime `const` and `fn` items are accessed directly through
  `<Term as Dom::AsTrait<...>>::CONST` / `::func(...)`.

### 3.3 `decl zfn`

```text
decl zfn ListBinOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T>;
```

- Carries the full domain contract with `intro::Interface<TArgs...>` and
  `intro::Lambda<TArgs..., I: Interface<TArgs...>>` (so functions are
  first-class values that can inhabit `List`, `Pair`, etc.).
- Adds the cross-crate orphan-safe application ABI:
  - `pub trait Domain<TArgs...>` — non-`Type` arguments as associated types.
  - `pub struct Ind<AllArgs...>` + `impl Domain<TArgs...> for Ind<AllArgs...>`.
  - `pub trait Eval<TArgs..., Input: Domain<TArgs...>> { type Out: Ret; }` —
    implemented on a downstream `zfn as`'s local `Body` type (RFC 2451
    orphan-safe in any crate!).
  - Forwarding blanket on `Lambda<TArgs..., I>` delegating to `I: Eval<...>`.
  - `pub type Apply<TArgs..., F: AsTrait<TArgs...>, TermArgs...> = <F as Eval<TArgs..., Ind<AllArgs...>>>::Out;`.

---

## 4. Clause-Functions (`zfn` and `zfn as Sig`)

### 4.1 Standalone `zfn` vs `zfn as Sig`

- **Standalone `zfn Name<Args...>: Ret`** emits `Domain<TArgs...>`,
  `Eval<TArgs...>: Domain<TArgs...>`, `Ind<AllArgs...>`, and
  `pub type Call<AllArgs...> = <Ind<AllArgs...> as Eval<TArgs...>>::Out;`.
- **`zfn as Sig Name<Args...>: Ret`** emits:
  - Local `pub struct Body;` + `impl<TArgs...> Sig::Interface<TArgs...> for Body {}`.
  - `pub type AsTerm<TArgs...> = Sig::Lambda<TArgs..., Body>;`.
  - `pub use Sig::Ind;`.
  - Local bridge `pub trait Eval<TArgs...>: Sig::Domain<TArgs...> { type Out: Ret; }`
    with a forwarding blanket from `Body: Sig::Eval<TArgs..., Input>`.
  - `pub type Call<AllArgs...> = <Sig::Ind<AllArgs...> as Eval<TArgs...>>::Out;`.
  - **Call-alias / obligation WF-alignment invariant:** routing `Call` through
    the local bridge `Eval` ensures the WF obligation of `Name::Call<Args...>`
    is literally `Name::Ind<Args...>: Name::Eval<TArgs...>` — identical to
    standalone `zfn`, while remaining definitionally equal to
    `Sig::Apply<TArgs..., AsTerm<TArgs...>, TermArgs...>` at every
    instantiation.

### 4.2 Call-site obligation minting

Because `dtt!` is purely syntactic, it scans expressions bottom-up (inner calls
first) and mints `where`-clause obligations:

- `Callee::Call<Args...>` → `Callee::Ind<Args...>: Callee::Eval<TypeArgs...>`.
- `Sig::Apply<TArgs..., F, TermArgs...>` →
  `F: Sig::Eval<TArgs..., Sig::Ind<TArgs..., TermArgs...>>`.

`TypeArgs` are detected syntactically: an argument is a type iff it is an
in-scope parameter bound by `Type` or a path whose final segment (ignoring
trailing `<...>`) is `AsType` (covering `Unit::AsType` without any special
case).

### 4.3 Pattern matching, expression scrutinees, and witnesses

Surface syntax: `match <scrut_expr> as <Dom::AsTrait<...>> { Ctor<...> => Body, ... }`.

- **Direct parameter scrutinee:** when `<scrut_expr>` at the top level of a
  `zfn` is one of its own parameters, each arm emits an `Eval` clause impl
  directly on `Ind<..., Ctor<...>, ...>`.
- **Expression scrutinees & nested matches:** when `<scrut_expr>` is an
  arbitrary expression (e.g. `Double::Call<N>`, `Config::Tag<C>`) or occurs
  nested inside an arm (including inside `zfn as Sig`), it lowers to a
  standalone child module `_match_k` capturing needed ambient variables (via
  transitive capture closure) plus a `__Scrut: Dom::AsTrait<...>` slot when the
  scrutinee is not a bare ambient identifier. The enclosing clause mints the
  scrutinee's own call obligations followed by `_match_k::Ind<...>: _match_k::Eval<...>`.
- **Exhaustiveness witness (`_match_k_check`):** every match emits a private
  `mod _match_k_check` implementing `Dom::Motive<...>` at `Unit::AsType` and
  `Dom::Matcher<...>` with every arm returning `Unit::Tt`. A missing arm fails
  here with `E0046`; a wrong field bound fails with `E0271`.

### 4.4 Compute blocks (`{ let ...; expr }`)

Braced `let` telescopes lower to a child module `_block_k` containing:
- `trait Capture<TArgs...>` (captured ambient variables),
- `trait ComputeBlock<TArgs...>: Capture<TArgs...>` (each `let` binding as an
  associated type plus `type __Return: Ret;`),
- `struct LocalCapture<Caps...>` implementing `Capture` and `ComputeBlock`.

Inside `impl ComputeBlock`'s `where`-clause, earlier `let` names are
transitively substituted with their right-hand sides (avoiding `Self::LetVar`
cycles that would trigger `E0275`), while the associated-type bodies keep
`Self::` projections.

### 4.5 Struct literals (`Dom::AsTrait<TArgs...> { items }`)

Struct literals lower to a child module `_struct_k` with a `Carrier<Caps...>`
struct (closed transitively over ambient bounds) implementing
`Dom::Interface<TArgs...>`. The expression evaluates to
`Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`.

---

## 5. `dtt-driver` Architecture

`crates/dtt-driver` (`rustc_driver` pass gated behind `--features driver`,
version-locked to `rustc 1.99.1`) plugs into regular Cargo builds via
`RUSTC_WORKSPACE_WRAPPER`, collects `Program<'tcx>` via `tcx.all_impls(Dtt::IsDtt)`
in `Callbacks::after_expansion`, enforces closed-world invariants (closed
`InferType`, strict arm bounds, Size-Change Termination) and preempts noisy
trait-solver errors (`E0046`, `E0119`, `E0271`/`E0284`, `E0275` on recursive
`let` bounds) before `analysis` runs, and wraps rustc's emitter (`DttEmitter`)
for remaining userspace diagnostics. See [`docs/driver.md`](docs/driver.md).

---

## Detailed Documentation (`docs/`)

- [`docs/kernel.md`](docs/kernel.md) — Minimal kernel (`crates/dtt`), uniform `{formation, intro, elim, conv}` ABI, and pure-Rust module layouts for `zenum`, `zstruct`, `decl zfn`, and `zfn`.
- [`docs/zenum.md`](docs/zenum.md) — `zenum` syntax, emitted Rust, `Matcher` exhaustiveness, common examples, and `match` usage.
- [`docs/zstruct.md`](docs/zstruct.md) — `zstruct` syntax, emitted Rust, manual vs. `dtt!` struct-literal instantiation (`ToSchema`), and projections.
- [`docs/zfn.md`](docs/zfn.md) — `decl zfn` / `zfn` / `zfn as Sig` syntax, calling conventions, `match` & `let` compute blocks, returning `zstruct`s, and worked recursive examples.
- [`docs/userspace.md`](docs/userspace.md) — Application patterns: typestate machines, trait-level configs (`zenum` inside `zstruct`), runtime dispatch, and cross-crate extensions.
- [`docs/macro_edsl.md`](docs/macro_edsl.md) — `crates/dtt-macros` architecture, type-flow pipeline diagram, and compiler stages.
- [`docs/driver.md`](docs/driver.md) — `crates/dtt-driver` proactive compiler pass, `Program<'tcx>`, Phase 2A/2B checks, and `DttEmitter`.
