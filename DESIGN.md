# Design — Dependent Type Theory on Rust's Trait Solver

## 1. Core Architecture

**Rustc itself is the kernel.** The `du_t3::program!` proc-macro lowers surface syntax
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
- **One uniform domain contract.** Every domain — `du_t3::Unit`, `zenum`,
  `zstruct`, and `decl zfn` — lowers into the exact same module shape
  (`formation`, `intro`, `elim`, `conv`, plus `AsTrait` carrying
  `TypeCheck<AsType<...>>`). Both `du-t3-macros` and `du-t3-driver`
  target this single shape.
- **Purely local, syntactic macro lowering.** `du_t3::program!` expands each item without
  consulting any other item's AST (verified by split `du_t3::program!` blocks and
  cross-crate definitions). Name resolution rides `use super::*;` chains and
  `du_t3::prelude::*`.
- **Single-entrypoint facade.** Users depend on `du-t3` alone: `du_t3::setup!();`
  imports the kernel prelude and `du_t3::program!` lowers surface syntax. Every
  emitted module carries its own lint allowances, so no crate-level
  `#![allow(...)]` is needed.
- **Zero-generic trait-cascade ABI (`Input` → `ImplCompute` → `Domain` → `Carrier`/`CanCall` → `Call`).**
  Every `zfn`, `zfn as Sig`, and `_match_k` capture uses 0-generic (lifetimes-only)
  `Input`, `ImplCompute`, and `Domain` traits over explicit bundle types
  (`InputArgs<...>`, `Arm{Ctor}<...>`), topped by `Carrier` + supertrait-ATB
  `CanCall<Args...>` (`Call<Args...> = <() as CanCall<Args...>>::Out`).
  All `: Type` parameters live in the generic lists of `AsType`, `AsTrait`,
  `Motive`, `Matcher`, `HasElim`, `InputArgs`, `CanCall`, `Capture`, and
  `ComputeBlock`, keeping normalization clean under both the default solver and
  `-Znext-solver`.

---

## 2. The Kernel (`crates/du-t3-core`) and the `du-t3` Facade

Hand-written, never macro-emitted, with zero dependencies; `crates/du-t3-core`
is re-exported wholesale by the `crates/du-t3` facade, so users depend on
`du-t3` alone, write `du_t3::program!`, and reach every kernel name as
before (`du_t3::Type`, `du_t3::prelude`, `du_t3::Unit`, ...):

- `pub trait Type {}` — open sort of types.
- `pub trait InferType { type Type: Type; }` — inference judgement.
- `pub trait TypeCheck<T: Type>: InferType<Type = T> {}` + blanket
  `impl<Term: InferType> TypeCheck<Term::Type> for Term {}` — checking
  judgement.
- `pub trait AssertEq<Rhs> {}` + reflexive blanket
  `impl<T> AssertEq<T> for T {}` — definitional equality.
- `pub mod Unit` — full expanded `zenum Unit { Tt }` domain (no bare-struct
  special case).
- `pub mod Void` — full expanded `zenum Void {}` empty domain (zero
  constructors) plus `Void::Absurd<T, V>` (ex falso quodlibet via `HasElim`).
- `pub mod Dtt` — self-hosted meta-domain (`MetaKind`, `Meta`, `IsDtt<Kind>`,
  `IsDttTerm<Kind>`) for O(1) cross-crate discovery in `du-t3-driver`.
- `pub mod prelude` — re-exports `AssertEq`, `Dtt`, `InferType`, `Type`,
  `TypeCheck`, `Unit`, and `Void`.

The facade `crates/du-t3` adds no kernel code of its own:

- `pub use du_t3_core::*;` — the kernel, under its `du_t3::` paths.
- `pub use du_t3_builtins::{builtin_fin_lit, builtin_nat_lit};` — the builtin
  Peano literal proc-macros of `crates/du-t3-builtins` (§4.6).
- `pub use du_t3_std as std;` (behind the default `std` feature) — the
  `T*`-prefixed practical standard library (`TBool`, `TNat`, `TOrdering`,
  `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`).
- `pub use du_t3_macros::program;` — the surface-syntax entry point, and
  `du_t3::setup!()` — the one-line prelude import (plus opt-in `require-driver`
  feature checking `cfg(du_t3_driver)` in user crates).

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

### 3.1 `zenum` (uniform ADTs and ATB-indexed GADTs)

```text
zenum List<T: Type> {
    Nil<T>,
    Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
}

zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
    VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
    VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
        => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
}
```

- Uniform domain parameters (`<Params...>`) may carry any bound (not only
  `: Type`) or none at all (`<T>`) and live on `AsType`, `AsTrait`, `HasElim`,
  `Motive`, and `Matcher`.
- Varying indices (`: <Indices...> -> Type`) live as generic parameters on
  `AsType<Params..., Indices...>` and as associated types on `HasElim<Params...>`
  and `Motive<Params...>`, while `Matcher<Params...>` carries the GAT
  `type Motive<Indices...>: Motive<Params..., Idx = Idx, ...>;`. An index bound
  may be omitted (`zenum TagBox<T: Type>: <Tag> -> Type`), in which case its
  associated types are declared bare (`type Tag;`) and a `match` binds it
  without a bound too (`Tag = B::Tag`).
- `AsTrait<Params...>` always carries `formation::Gate + HasElim<Params...> + TypeCheck<AsType<Params..., Self::Idx, ...>> + Dtt::IsDttTerm<Dtt::MetaKind::Zenum>`.
- Fresh binder sugar (`Tail: Vec::AsTrait<T, N = NPrev>`) desugars to
  `Tail: super::AsTrait<T>` with `NPrev ↦ Tail::N` in the constructor's `=>`
  result.
- `intro` defines one struct per constructor (`Nil<T>`, `Cons<T, Head, Tail>`,
  `VNil<T>`, `VCons<T, Head, Tail>`).
- `Matcher<Params...>` carries one GAT arm per constructor with all fields
  first, then one `IH_{field}` per recursive field (exact order matched by
  `conv`).
- `AsTrait<Params...>` has a blanket impl for all
  `Term: Gate + HasElim<Params...> + TypeCheck<AsType<Params..., Term::Idx, ...>> + IsDttTerm<Zenum>`.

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
- An optional `where` clause (`zstruct Dom<...> where Preds { ... }`) is a
  well-formedness precondition on the parameters and rides every
  parameterized item of the domain (checked at each use site).

### 3.3 `decl zfn`

```text
decl zfn ListBinOp<T: Type, L1: List::AsTrait<T>, L2: List::AsTrait<T>>: List::AsTrait<T>;
```

- Carries the full domain contract (`formation`, `intro::{Interface, Lambda}`,
  `elim`, `AsTrait`, `conv`) so functions are first-class values that can
  inhabit `List`, `Pair`, etc.
- Uses the cross-crate orphan-safe **`Eval`-free positional `Input` / `Domain` / `Apply`** ABI:
  - Positional `pub trait Input` (`type _0`, `type _1`, ...), `InInput<AllArgs...>`,
    `pub trait Domain: Input { type Out: Ret; }`, and `InDomain<AllArgs...>`.
  - `intro::Interface<TArgs...>` and `AsTrait<TArgs...>` carry the GAT
    `type InputArgs<TermArgs...>: InInput<AllArgs...>;` (implemented on a
    downstream `zfn as`'s local `Witness` type — RFC 2451 orphan-safe in any crate).
  - `pub type Apply<TArgs..., F: AsTrait<TArgs...>, TermArgs...> where F::InputArgs<TermArgs...>: Domain<...>, <where_preds> = <F::InputArgs<TermArgs...> as Domain>::Out;`.
- An optional `where` clause adds call-site preconditions to `Input`, `InInput`,
  `Domain`, `InDomain`, `Interface`, `AsTrait`, and `Apply`; a bare
  `AssertEq<L, R>` predicate is sugar for `L: AssertEq<R>`.

---

## 4. Clause-Functions (`zfn` and `zfn as Sig`)

### 4.1 Standalone `zfn` vs `zfn as Sig` (`CanCall` 0-Generic Cascade ABI)

- **Standalone `zfn Name<Args...>: Ret`** emits:
  - `pub trait Input` (associated types for parameters) + `pub struct InputArgs<Args...>`
    (registered with `Dtt::Meta::Interface` and `Dtt::IsDtt<Dtt::MetaKind::Zfn>`)
    + `InInput<Args...>`.
  - `pub trait ImplCompute: Input { [type __PreK: ...;] type _Ret: Ret; }`
    (internal computation) and `pub trait Domain: Input { [type __PreK: ...;] type Out: Ret; }`
    + `InDomain<Args...>`.
  - Hidden `Carrier<Args...>` (`impl Carrier<Args...> for () { type In = InputArgs<Args...>; }`),
    `pub trait CanCall<Args...>: Carrier<..., In = InputArgs<...>> + Carrier<..., In: Domain<..., Out = <Self as CanCall<...>>::Out>> { type Out: Ret; }`,
    and `pub type Call<Args...> where (): CanCall<Args...> = <() as CanCall<Args...>>::Out;`.
  - Plain Rust callers can write `(): Name::CanCall<Args...>` (domain membership)
    or `(): Name::CanCall<Args..., Out = Expected>` (normalizing definitional equality).
- **`zfn as Sig Name<Args...>: Ret`** emits:
  - Local `pub struct Witness;` + `impl<TArgs...> Sig::Interface<TArgs...> for Witness { type InputArgs<TermArgs...> = InputArgs<AllArgs...>; }`.
  - `pub type AsTerm<TArgs...> = Sig::Lambda<TArgs..., Witness>;`.
  - Local `pub struct InputArgs<AllArgs...>` (registered with `Dtt::IsDtt<Dtt::MetaKind::Zfn>`)
    implementing `Sig::Input`, pinned local `pub trait ImplCompute: Sig::Input<...>`,
    and `impl Sig::Domain for InputArgs<AllArgs...>`.
  - Local `Carrier`, `CanCall`, and `Call` over `Sig::Domain`.

### 4.2 Call-site obligation minting

Because `du_t3::program!` is purely syntactic, it scans expressions bottom-up (inner calls
first) and mints `where`-clause obligations without guessing type arguments:

- `Callee::Call<Args...>` → `(): Callee::CanCall<Args...>`.
- `Sig::Apply<TArgs..., F, TermArgs...>` → `<F as Sig::AsTrait<TArgs...>>::InputArgs<TermArgs...>: Sig::InDomain<TArgs..., TermArgs...>`.

Calls appearing in a `zfn`'s own return bound (e.g. `Add::Call<V1::N, V2::N>`)
are pinned as `__PreK: Callee::Domain + AssertEq<...>` associated types on
`ImplCompute`/`Domain` and elaborated onto `CanCall`'s supertraits, keeping
body-internal calls hidden from `CanCall`.

### 4.3 Pattern matching, indexed ATBs, expression scrutinees, and `=> !`

Surface syntax:
`match <scrut_expr> as <Dom::AsTrait<Params..., Idx [: Bound] = Expr, ...>> { Ctor<...> => Body, ... }`.

- **Eliminator-driven `_match_k` cascade:** every `match` (top-level parameter
  scrutinees, expression scrutinees, and nested matches, in both `zfn` and
  `zfn as Sig`) lowers uniformly through a child module `_match_k` containing:
  - Stripped capture telescope `Input`, `ImplCompute`, `Domain`, `InDomain`,
    zero-generic `DomainAsType`, `Motive`, and `Matcher`.
  - One unbounded `pub struct Arm{Ctor}<Captures..., Fields..., IHs...>` per
    constructor implementing `InferType<Type = DomainAsType>` and `Input`.
  - Each normal arm emits `impl ImplCompute for Arm{Ctor}` and
    `impl Domain for Arm{Ctor}`; an impossible arm (`Ctor<...> => !`) omits
    `ImplCompute` and `Domain` so reaching it fails cleanly with `E0277`
    (`Arm{Ctor}: Domain` not satisfied).
  - The enclosing `ImplCompute` delegates directly through
    `<<Scrut as Dom::HasElim<...>>::Elim<_match_k::Matcher<...>> as _match_k::Domain>::Out`.
- **Native exhaustiveness & determinism:** `impl Dom::Matcher for _match_k::Matcher`
  directly performs real computation — there is no separate `_match_k_check`
  witness or `Unit::Tt` dummy. A missing arm fails directly on `Matcher` with
  `E0046`; a wrong field bound fails with `E0271`; a duplicate constructor arm
  fails with `E0119` on `impl Input for Arm{Ctor}`.
- **Indexed ATBs:** when matching an indexed `zenum` (like `Vec`, `Fin`, `Eq`,
  `Expr`), users bind each index via `Idx [: Bound] = Expr`. `_match_k::Motive`
  gives each bound index a parameter carrying exactly the written bound — none
  when omitted — and `{Dom}::Motive`'s own `type Idx` declaration checks it.
  `_match_k` checks the scrutinee against the written ATBs via
  `_scrut_atb_check`, and `du-t3-driver` rejects indexed `zenum` matches inside
  `du_t3::program!` that omit any declared index binding.
- **Inferred scrutinee types:** `as Dom::AsTrait<...>` may be omitted when the
  scrutinee is a bare in-scope variable (a `zfn` parameter, an arm pattern
  binding, or a `let` binding); the variable's `Domain::AsTrait<...>` bound is
  inherited verbatim. Compound expressions must keep the explicit form.

### 4.4 Compute blocks (`{ let ...; body }`)

Braced `let` telescopes lower to a child module `_block_k` containing:
- `trait Capture<Caps...>` (the block's context: every captured ambient
  variable as a generic parameter carrying its own surface bound — unbounded
  and Rust-trait-bounded parameters included),
- `trait ComputeBlock<Caps...>: Capture<Caps...>` (each `let` binding as an
  associated type plus `type __Return: Ret;`),
- `struct LocalCapture<Caps...>` implementing `Capture` and `ComputeBlock`.

Captures are therefore always named directly inside the block's bounds, never as
opaque `Self::Name` projections, so a capture may be mentioned inside another
capture's bound.

The tail is any body form (an expression, a `match`, a struct literal, or a
nested block) and is lowered with the captures and the `let` bindings in scope.

Inside `impl ComputeBlock`'s `where`-clause, earlier `let` names are
transitively substituted with their right-hand sides (avoiding `Self::LetVar`
cycles that would trigger `E0275`), while the associated-type bodies keep
`Self::` projections.

### 4.5 Struct literals (`Dom::AsTrait<TArgs...> { items }`)

Struct literals lower to a child module `_struct_k` with a `Carrier<Caps...>`
struct (closed transitively over ambient bounds) implementing
`Dom::Interface<TArgs...>`. The expression evaluates to
`Dom::Data<TArgs..., _struct_k::Carrier<Caps...>>`. The same lowering applies
to inline literals written inside expressions (constructor arguments, call
arguments, `let` right-hand sides, literal fields, scrutinees).

Explicit `where` clauses on `zfn`, `zfn as Sig`, and `decl zfn` are call-site
preconditions: they ride `InputArgs` / `InInput` / `InDomain` / `Carrier` /
`CanCall` / `Call` / `Apply` and every `ImplCompute` / `Domain` arm impl.

### 4.6 Module-attached `impl Dom { ... }` and builtin literals

An `impl Dom { ... }` block written in the same `program!` block as a `zenum`
or `zstruct` merges into that domain's `pub mod Dom`, in declaration order:

- `[pub] macro_rules! name { ... }`: usable as `Dom::name!(...)` crate-wide;
  with `pub`, exported for other crates through a hidden
  `#[macro_export] macro_rules! __du_t3_<Dom>_<name>_<hash>` re-exported as
  `name`.
- Associated `zfn` / `zfn as Sig`: the module is nested in `Dom` and the
  receiver sugar `Self` becomes an ordinary telescope parameter
  `__Self: Dom::AsTrait<target_args...>` (refined by `Self<N = ...>`, or
  replaced by `Self: Bound`); the `impl` parameters are prepended to the
  telescope. Callers write `Dom::Name::Call<...>`.
- Ordinary Rust items (`pub fn`, `const`, `type`, `trait`, `impl`, ...),
  passed through verbatim.
- An `impl` block targeting anything other than a `zenum` / `zstruct` of the
  same block is rejected with a spanned `compile_error!` on the target.

`crates/du-t3-builtins` (re-exported as `du_t3::builtin_nat_lit!` and
`du_t3::builtin_fin_lit!`) expands Peano literals syntactically:
`builtin_nat_lit!(n, Zero, Succ)` yields `n` layers of `Succ`, and
`builtin_fin_lit!(i below n, FZero, FSucc, Zero, Succ)` yields the `i`-th
element of `TFin<Succ^n(Zero)>` (rejecting `i >= n`). Wrapped in a
module-attached macro in `du_t3::std`, they give `TNat::lit!(4)` and
`TFin::lit!(2 below 5)`.

---

## 5. `du-t3-driver` Architecture

`crates/du-t3-driver` (`rustc_driver` pass gated behind `--features driver`,
version-locked to `rustc 1.99.1`, Linux/macOS Unix target) provides both
build-time verification and interactive IDE/agent tooling from one library:

- **`du-t3-driver` shim + `du-t3-driver-impl` + `cargo-du-t3`**: a zero-`rustc_private`
  `RUSTC_WORKSPACE_WRAPPER` shim `exec`s real `rustc` on probes, proc-macros,
  and non-`du-t3` crates, and dispatches `du-t3` crates to `du-t3-driver-impl`
  with `--cfg du_t3_driver`. `cargo-du-t3` exposes `cargo du-t3 check|test|build|mcp|lsp`.
- **Proactive compiler pass (`program/`, `checks/`, `pretty.rs`, `diag.rs`, `emitter.rs`)**:
  collects `Program<'tcx>` via `tcx.all_impls(Dtt::IsDtt)` in
  `Callbacks::after_expansion`, enforces closed-world invariants (closed
  `InferType`, strict arm bounds, explicit ATB index bindings, Size-Change
  Termination with cycle traces), preempts noisy trait-solver errors before
  `analysis`, and renders surface DTT terms (`pretty.rs`) into both `[dtt]`
  stderr output and pure in-memory `DttDiagnostic` structs.
- **In-process `service/` + official `rmcp` MCP + `lsp-server` LSP**:
  `WorkspaceService` runs `rustc_driver` on fresh 16 MB worker threads under a
  process-wide `COMPILER_LOCK` with in-memory `FileLoader` overlays (zero
  subprocess JSON IPC, zero temp files), backing `cargo du-t3 mcp --project-dir .`
  and `cargo du-t3 lsp`. See [`docs/driver.md`](docs/driver.md).

---

## Detailed Documentation (`docs/`)

- [`docs/kernel.md`](docs/kernel.md) — Minimal kernel (`crates/du-t3-core`, re-exported by the `crates/du-t3` facade), uniform `{formation, intro, elim, conv}` ABI, pure-Rust module layouts for `zenum`, `zstruct`, `decl zfn`, and `zfn`, module-attached `impl Dom { ... }` blocks, and the builtin literal macros.
- [`docs/zenum.md`](docs/zenum.md) — `zenum` syntax, emitted Rust, `Matcher` exhaustiveness, common examples, `match` usage, and attaching items with `impl Dom { ... }`.
- [`docs/zstruct.md`](docs/zstruct.md) — `zstruct` syntax, emitted Rust, manual vs. `du_t3::program!` struct-literal instantiation (`ToSchema`), projections, and `impl Dom { ... }` on a record domain.
- [`docs/zfn.md`](docs/zfn.md) — `decl zfn` / `zfn` / `zfn as Sig` syntax, calling conventions, `match` & `let` compute blocks, returning `zstruct`s, worked recursive examples, and associated `zfn`s with the `Self` receiver.
- [`docs/userspace.md`](docs/userspace.md) — Application patterns: typestate machines, trait-level configs (`zenum` inside `zstruct`), runtime dispatch, and cross-crate extensions.
- [`docs/macro_edsl.md`](docs/macro_edsl.md) — `crates/du-t3-macros` architecture, type-flow pipeline diagram, and compiler stages.
- [`docs/driver.md`](docs/driver.md) — `crates/du-t3-driver` proactive compiler pass, `Program<'tcx>`, Phase 2A/2B checks, and `DttEmitter`.
