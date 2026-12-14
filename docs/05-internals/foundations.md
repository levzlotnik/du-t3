# Kernel & Trait-Solver Foundations

The core architectural bet of **`du-t3`** is simple: **do not write a type checker — make `rustc`'s own trait solver the sole soundness kernel.**

---

## 1. Minimal Kernel Philosophy

Traditional dependent-type systems embedded in host languages either run an external checker (splitting the build and trusting two different type worlds) or encode everything with fragile ad-hoc traits that leak implementation details across crates.

In `du-t3`:
- **`crates/du-t3-core`** is a tiny, zero-dependency, hand-written kernel defining only **6 judgement traits** (`Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`), **10 empty global `Dtt::*` marker supertraits** (`AsTrait`, `Motive`, `Matcher`, `HasElim`, `Interface`, `CanCall`, `ComputeBlock`, `MatchInput`, `ArmCheck`, `ReturnCheck`), **`Unit`**, **`Void`** (`Void::Absurd`), and the self-hosted **`Dtt::ExprKind`** meta-domain. It is never macro-emitted.
- **`crates/du-t3-macros`** is an untrusted syntax translator: even if the proc-macro emitted malformed code, `rustc` itself rejects every ill-typed term, non-exhaustive match, duplicate arm, rogue constructor, or broken equality witness.
- **`crates/du-t3-driver`** (`cargo-du-t3`) is a proactive reflection, termination, typed-hole, and UX pass that sits *above* the kernel: it gives crisp `[dtt]` errors and IDE/MCP interactivity without ever weakening `rustc`'s soundness guarantees.

### Plain Stable `rustc` vs. `cargo-du-t3`

| Guarantee | Plain Stable `rustc` (`du-t3-core` + `du-t3-macros`) | Added by `cargo-du-t3` (`du-t3-driver`) |
|---|---|---|
| Type checking & conversion (`TypeCheck` / `IsDefEq`) | **Enforced** (`E0277`, `E0271`) | Preempted with pretty `[dtt]` diffs + `eval` / `check-eq` |
| Match exhaustiveness & determinism | **Enforced** (`E0046`, `E0119`) | Paste-ready arm synthesis (`suggest-arms`, LSP quick-fixes) |
| Constructor & `zstruct` closure / sealing | **Enforced** (`E0277`, `E0603` on private `seal::Sealed`) | Closed-world audit across rogue `InferType` / `Gate` impls |
| GADT index refinement (ATB bounds) | **Enforced** (`E0271`) | Explicit `missing_atb` check before solver overflow |
| Named typed holes (`?name`) | **Rejected** (`E0277` — uninhabited `Hole` cannot evaluate) | Full backwards obligation inference, suggestions, `fill-hole` |
| Totality / termination | Solver recursion limit (`E0275`) at call sites | Proactive **Size-Change Termination (SCT)** at definition time |

---

## 2. The Six Core Judgement Traits (`crates/du-t3-core/src/lib.rs`)

Every DTT concept in `du-t3` bottoms out in six traits re-exported through `du_t3::prelude::*` (`du_t3::setup!();`):

```rust,compiles
/// 1. Syntax: every canonical value, type former, unevaluated application,
///    match arm, attachment, and hole carries its syntactic `Dtt::ExprKind`.
pub trait Expr {
    type __DttExprKind: Dtt::ExprKind::AsTrait;
}

/// 2. Evaluation: reduces an `Expr` to its weak-head normal form `__DttEvalOut`.
///    Deliberately acyclic (no `: Expr` bound on `__DttEvalOut`, so functions
///    returning ordinary Rust types like `u32` or `T: Clone` normalize too).
pub trait Eval: Expr {
    type __DttEvalOut;
}

/// 3. Definitional equality (arity-1): holds iff both sides normalize under
///    `Eval` to the exact same Rust type.
pub trait IsDefEq<Rhs: Eval>: Eval<__DttEvalOut = <Rhs as Eval>::__DttEvalOut> {}
impl<L: Eval, R: Eval<__DttEvalOut = L::__DttEvalOut>> IsDefEq<R> for L {}

/// 4. Sort of types: every DTT type is normalizable under `Eval`. Open.
pub trait Type: Eval {}

/// 5. Type inference: every typed expression carries its `Type` syntactically
///    (without forcing evaluation of `Self`).
pub trait InferType: Expr {
    type Type: Type;
}

/// 6. Conversion-based type checking: `Self` checks against `T` iff its
///    inferred type is definitionally equal to `T`.
pub trait TypeCheck<T: Type>: InferType<Type: IsDefEq<T>> {}
impl<Term: InferType, T: Type> TypeCheck<T> for Term where Term::Type: IsDefEq<T> {}
```

### Design Invariants of the Six Judgements

1. **Separation of `Expr` and `Eval`**: Classifying syntax (`<T as Expr>::__DttExprKind`) never triggers evaluation (`<T as Eval>::__DttEvalOut`). That lets `du-t3-driver` discover and classify every domain, constructor, application, match, block, struct literal, attachment, and `?name` hole in **one pass** over `tcx.all_impls(Expr)` — even when a crate contains unfinished holes or ill-typed `Eval` obligations.
2. **Acyclic `Eval`**: Leaving `__DttEvalOut` unbounded allows `zfn`s and `decl zfn`s to return ordinary Rust types (`u32`, `&'a str`, `Option<T>`) alongside DTT terms without fake wrappers or cyclic solver recursion.
3. **Arity-1 `IsDefEq<Rhs>`**: Elaborating `Eval<__DttEvalOut = <Rhs as Eval>::__DttEvalOut>` directly as a supertrait hands `rustc`'s solver normalized equality in any `where` clause.
4. **Conversion inside `TypeCheck<T>`**: Requiring `InferType<Type: IsDefEq<T>>` (instead of rigid `InferType<Type = T>`) makes large elimination (`PickType::App<TBool::True, TNat::AsType, TBool::AsType>`) work seamlessly.

### The `AsTrait` Supertrait Axiom

Every domain `Dom` (`zenum`, `zstruct`, or `decl zfn`) defines a sealed point judgement trait `Dom::AsTrait<'a..., Params...>` obeying:

```rust,compiles
pub trait AsTrait<'a..., Params...>:
    Dtt::AsTrait
    + formation::Gate<'a..., Params...>
    + TypeCheck<AsType<'a..., Params...>>
    + HasElim<'a..., Params...>
    + Eval
{
    /* optional zstruct items / ATB indices */
}
```

Because `TypeCheck<Dom::AsType<...>>` is always a supertrait of `Dom::AsTrait<...>`, any `X: Dom::AsTrait<...>` upcasts automatically to `TypeCheck<Dom::AsType<...>>`, while constructor closure (`Gate`) and elimination (`HasElim`) stay strictly sealed.

---

## 3. Trait-Solver Evaluation & Normalization

1. **Canonical values are self-evaluating**: Every constructor (`Nat::Zero`, `Nat::Succ<N>`), type former (`Nat::AsType`), record carrier (`Config::Data<I>`), and lambda (`Sig::Lambda<..., F>`) implements `Eval<__DttEvalOut = Self>`.
2. **Function applications (`App`, `Eval`, `CanCall`, `Call`)**:
   - `Fn::App<Args...>` (`Dtt::ExprKind::ZfnApp<Fn::AsTerm>`) carries the unevaluated call and implements `Eval<__DttEvalOut = ...>`.
   - A sealed definition-time return check (`_ReturnCheck: Dtt::ReturnCheck`) guarantees the body satisfies `RetBound` universally in `Fn`'s own generic environment.
   - `Fn::CanCall<Args...>: Dtt::CanCall` exposes `type Out: RetBound;` implemented for `()`, and `Fn::Call<Args...>` projects `<() as CanCall<Args...>>::Out`.
3. **Two-step lazy elimination (`HasElim::Elim` + `Eval`)**:
   - Every `match` lowers into a child module `_match_k` containing `MatchAsType`, `Motive`, `Matcher<Caps...>`, and one nominal `Arm{Ctor}<Caps..., Fields...>` per constructor.
   - `<Scrut as Dom::HasElim>::Elim<_match_k::Matcher<Caps...>>` reduces via `Dom::conv` to the nominal struct `Arm{Ctor}<...>` **without evaluating any arm**.
   - Only the selected `Arm{Ctor}` is then reduced by `Eval`. Unselected branches (including recursive branches on `Zero` and impossible `=> !` branches, which deliberately omit `Eval` and `ArmCheck`) are never evaluated!
4. **0-generic `decl zfn::{Input, ReturnCheck}`**:
   - A `decl zfn` keeps `Input<'a...>` and `ReturnCheck<'a...>` free of type generics (carrying all type and term parameters as associated types on `Input`), letting `adapters::pi_<hash>::Adapter` unify cleanly with `Sig::Apply` without higher-ranked projection ambiguity.

---

## 4. Uniform Module Convention, Domain ABI & Sealing

The **"U"** in **`du-t3`** (**Dependent *Uniform* Type Theory in Traits**) means **Rust's module system itself participates in sealing, lexical scoping, computation, and cross-crate reflection.** Every DTT domain and every computational step mints a Rust `pub mod` obeying one of nine uniform conventions pinned in `du-t3-macros/src/convention.rs`:

| Module Kind | Minted Module Path | Role | Key Items |
|---|---|---|---|
| **`zenum`** | `pub mod Dom` | Closed inductive type / GADT | `{formation, intro, elim, conv}`, `AsType`, `AsTrait`, `Ctor`s, attached `impl Dom` items |
| **`zstruct`** | `pub mod Dom` | Dependent record + runtime carrier | `{formation, intro, elim, conv}`, `Interface`, `Data<..., I>`, `AsTrait`, `AsDynTrait`, field aliases |
| **`decl zfn`** | `pub mod Sig` | First-class dependent Pi type | `{formation, intro, elim, conv}`, 0-generic `Input` & `ReturnCheck`, `Interface`, `Lambda`, `App`/`CanCall`/`Call` |
| **`zfn`** | `pub mod Fn` (or `Dom::Fn`) | Clause function & lexical root | `AsTerm`, `App`, `CanCall`, `Call`, plus child `_match_k` / `_block_k` / `_struct_k` / `holes` modules |
| **Match cascade** | `pub mod _match_k` | Lazy branch elimination & capture scope | `MatchAsType`, `Motive`, `Matcher<Caps...>`, `Arm{Ctor}<Caps..., Fields...>`, `ArmCheck`, `__scope`/`__fn` |
| **Compute block** | `pub mod _block_k` | Sequential `let` bindings & lexical scope | `LocalCapture<Caps...>`, `ComputeBlock` (`type X: Bound = ...;`, `type __Return = ...;`) |
| **Struct literal** | `pub mod _struct_k` | Anonymous inline `zstruct` witness | `Carrier<Caps...>` implementing `Dom::Interface<Args...>` |
| **Named typed hole** | `pub mod holes { pub mod <name> }` | Uninhabited hole carrier scoped to owner `zfn` | `Hole<Caps...>` tagged with `Dtt::ExprKind::Hole<Owner::AsTerm, Enclosing>` |
| **Pi attachment** | `pub mod adapters { pub mod pi_<hash> }` | Collision-free cross-crate `impl Fn as Sig;` bridge | `Adapter<...>` implementing `Sig::Input`, `Eval`, `Sig::ReturnCheck` + `impl Sig::Interface for Handle::AsTerm` |

### Recursive Module Nesting Inside `zfn`

`zfn` emission never flattens nested expressions into one module — it **recursively nests Rust `pub mod`s** (`emit_child_mod`) 1-to-1 with the lexical tree of the `zfn` body, forwarding scope depth-invariantly via `use super::__fn::*; use super::__scope; use super::__fn;`:

```mermaid
flowchart TD
    fn["<code>pub mod Process</code><br/><code>AsTerm</code> · <code>App&lt;N, M&gt;</code> · <code>CanCall</code> · <code>Call</code>"]
    m0["<code>pub mod _match_0</code> (outer <code>match N</code>)<br/><code>Matcher</code> · <code>ArmZero</code> · <code>ArmSucc</code>"]
    s_zero["<code>pub mod _struct_0</code> (literal in <code>Zero</code> arm)<br/><code>Carrier</code> (<code>impl Config::Interface</code>)"]
    b0["<code>pub mod _block_0</code> (<code>{ let Twice = ...; ... }</code> in <code>Succ</code> arm)<br/><code>LocalCapture&lt;K, M&gt;</code> · <code>ComputeBlock</code>"]
    m1["<code>pub mod _match_0</code> (inner <code>match M</code> in block tail)<br/><code>Matcher</code> · <code>ArmFast</code> · <code>ArmSafe</code>"]
    s_fast["<code>pub mod _struct_0</code> (<code>Fast</code> literal)"]
    s_safe["<code>pub mod _struct_1</code> (<code>Safe</code> literal)"]

    fn --> m0
    m0 --> s_zero
    m0 --> b0
    b0 --> m1
    m1 --> s_fast
    m1 --> s_safe
```

*(Named typed holes stay flat per function under `Process::holes::<name>` so `?name` paths are unique within `Process`, while their `Dtt::ExprKind::Hole<__fn::AsTerm, Enclosing>` tag points directly at the exact nested `MatchArm`, `Matcher`, `Block`, `StructCarrier`, or `ZfnApp` carrier.)*

### The Four Domain Positions (`{formation, intro, elim, conv}`)

Every domain — hand-written in `du-t3-core` (`Unit`, `Void`, `Dtt::ExprKind`) or emitted by `du_t3::program!` — obeys the exact same layout:

```mermaid
flowchart TD
    subgraph formation ["formation"]
        sealed["<code>seal::Sealed</code> (<code>pub(super)</code>)"]
        gate["<code>Gate&lt;...&gt;: Sealed</code>"]
        astype["<code>AsType&lt;...&gt;: Expr + Eval + Type</code>"]
        sealed --> gate
    end

    subgraph intro ["intro"]
        ctor["<code>Ctor</code> / <code>Data&lt;..., I&gt;</code> / <code>Lambda&lt;..., F&gt;</code><br/><code>impl Sealed + Gate + Expr + Eval + InferType</code>"]
    end

    subgraph elim ["elim"]
        motive["<code>Motive: Dtt::Motive { type At&lt;P&gt;: Type }</code>"]
        matcher["<code>Matcher: Dtt::Matcher { type Motive; arms... }</code>"]
        haselim["<code>HasElim: Dtt::HasElim { indices...; type Elim&lt;M&gt; }</code>"]
        motive --> matcher
        matcher --> haselim
    end

    subgraph conv ["conv"]
        beta["<code>impl HasElim for Ctor/Data/Lambda</code><br/><code>type Elim&lt;M&gt; = M::Arm&lt;...&gt;</code>"]
    end

    astrait["<code>AsTrait&lt;...&gt;: Dtt::AsTrait</code><br/><code>Gate + TypeCheck&lt;AsType&gt; + HasElim + Eval</code><br/>(blanket impl)"]

    ctor -. "implements" .-> sealed
    ctor -. "infers" .-> astype
    ctor --> beta
    beta -. "implements" .-> haselim
    gate --> astrait
    astype --> astrait
    haselim --> astrait
```

### Cross-Crate Sealing, Kernel Domains & Non-Vacuity Teeth

- **Sealing**: `formation::seal` is `pub(super)` — visible inside `pub mod Dom`, completely private everywhere else. Forging `impl Dom::formation::Gate for Rogue {}` fails with **`E0277`** (`Rogue: seal::Sealed` unsatisfied); attempting to name `Dom::formation::seal::Sealed` fails with **`E0603`** (private module).
- **Kernel domains**: `Unit` (`crates/du-t3-core/src/unit.rs`, full expanded `zenum Unit { Tt }`) and `Void` (`crates/du-t3-core/src/void.rs`, empty `zenum Void {}` + `pub type Absurd<T: Type, V: AsTrait> = <V as elim::HasElim>::Elim<AbsurdMatcher<T>>`, proving *ex falso quodlibet* with zero `unsafe`).
- **Non-vacuity teeth (`crates/du-t3-core/src/teeth.rs`)**: `#[cfg(test)]` positive witnesses plus corpus UI fixtures (`nonvacuity_wrong_assert_eq.rs`, `rogue_gate_cross_crate.rs`, `seal_path_private.rs`) guard against accidentally vacuous trait bounds.

---

## 5. Self-Hosted Reflection (`Dtt::ExprKind` & 10 Global `Dtt::*` Markers)

`du-t3-driver` discovers every DTT struct and trait across an entire Cargo dependency graph **strictly through `rustc`'s trait system — never by string-matching item, trait, or module names**.

### The 17 Relational Constructors of `Dtt::ExprKind` (`crates/du-t3-core/src/dtt/expr_kind.rs`)

| # | `Dtt::ExprKind` Constructor | Tagged Struct (`Self`) | Relational Type Arguments |
|---|---|---|---|
| 1 | `Zenum` | `{Dom}::AsType<...>` | — |
| 2 | `ZenumCtor<Of>` | `{Dom}::{Ctor}<...>` | `Of`: `Expr<__DttExprKind = Zenum>` |
| 3 | `Zstruct` | `{Dom}::AsType<...>` | — |
| 4 | `ZstructData<Of>` | `{Dom}::Data<..., I>` | `Of`: `Expr<__DttExprKind = Zstruct>` |
| 5 | `Pi` | `{Sig}::AsType<...>` | — |
| 6 | `PiLambda<Of>` | `{Sig}::Lambda<..., F>` | `Of`: `Expr<__DttExprKind = Pi>` |
| 7 | `Zfn` | `{Fn}::AsTerm` | — |
| 8 | `ZfnApp<Fn>` | `{Fn}::App<...>` | `Fn`: `Expr<__DttExprKind = Zfn>` |
| 9 | `PiApp<Sig>` | `{Sig}::App<...>` | `Sig`: `Expr<__DttExprKind = Pi>` |
| 10 | `PiAdapter<Sig, Fn>` | `adapters::pi_<hash>::Adapter<...>` | `Sig`: `Pi`, `Fn`: `Zfn` |
| 11 | `Motive<Dom>` | `_match_k::Motive` / `ApplyMotive` / `AbsurdMotive` | `Dom`: `IsDomainKind` |
| 12 | `Matcher<Dom, Of>` | `_match_k::Matcher<...>` / `ApplyMatcher` / `AbsurdMatcher` | `Dom`: `IsDomainKind`, `Of`: `Motive<Dom>` |
| 13 | `MatchArm<Dom, M, Of>` | `_match_k::Arm{Ctor}<...>` | `Dom`, `M`: `Motive<Dom>`, `Of`: `Matcher<Dom, M>` |
| 14 | `StructCarrier<Of>` | `_struct_k::Carrier<...>` | `Of`: `Expr<__DttExprKind = Zstruct>` |
| 15 | `Block<In>` | `_block_k::LocalCapture<...>` | `In`: `Expr<__DttExprKind = Zfn>` |
| 16 | `InternalType` | `MatchAsType`, `ApplyAsType` | — |
| 17 | `Hole<In, Enclosing>` | `<zfn>::holes::<name>::Hole<Caps...>` | `In`: `Zfn`, `Enclosing`: `IsHoleEnclosingKind` |

Two sealed sub-kind markers enforce relational well-formedness inside `rustc`:
- **`IsDomainKind`**: implemented only for `Zenum`, `Zstruct`, and `Pi`.
- **`IsHoleEnclosingKind`**: implemented only for `ZfnApp`, `MatchArm`, `Matcher`, `Block`, and `StructCarrier`.

### The 10 Global `Dtt::*` Marker Supertraits (`crates/du-t3-core/src/dtt/mod.rs`)

Each marker has a blanket `impl<T: ?Sized> Dtt::* for T {}`, adding zero burden to user code while letting `du-t3-driver` classify every DTT trait via `explicit_super_clauses_of`:

| # | Kernel Marker Trait | Subtraits Carrying This Supertrait | Owning Module |
|---|---|---|---|
| 1 | `Dtt::AsTrait` | `{Dom}::AsTrait` (`zenum`, `zstruct`, `decl zfn`, `Unit`, `Void`, `ExprKind`) | `{Dom}` |
| 2 | `Dtt::Motive` | `{Dom}::elim::Motive` | `{Dom}` |
| 3 | `Dtt::Matcher` | `{Dom}::elim::Matcher` | `{Dom}` |
| 4 | `Dtt::HasElim` | `{Dom}::elim::HasElim` | `{Dom}` |
| 5 | `Dtt::Interface` | `{Dom}::intro::Interface` (`zstruct`, `decl zfn`) | `{Dom}` |
| 6 | `Dtt::CanCall` | `{Fn}::CanCall`, `{Sig}::CanCall` | `{Fn}` / `{Sig}` |
| 7 | `Dtt::ComputeBlock` | `_block_k::ComputeBlock` | `_block_k` |
| 8 | `Dtt::MatchInput` | `_match_k::Input` | `_match_k` |
| 9 | `Dtt::ArmCheck` | `_match_k::ArmCheck` | `_match_k` |
| 10 | `Dtt::ReturnCheck` | `{Fn}::_ReturnCheck`, `{Sig}::ReturnCheck` | `{Fn}` / `{Sig}` |

---

## 6. Solver Mechanics & `-Znext-solver`

1. **`ParamEnv` elaboration**: `X: Dom::AsTrait<...>` elaborates to `Gate + TypeCheck<AsType> + HasElim + Eval`; `L: IsDefEq<R>` elaborates to `Eval<__DttEvalOut = <R as Eval>::__DttEvalOut>`; GADT ATB equalities (`V: TVec::AsTrait<T, N = TNat::Succ<K>>`) enter `ParamEnv` directly for normalization.
2. **Preventing `E0284` / `E0271` shadowing**: Nominal carriers (`Arm{Ctor}`, `LocalCapture`, `Carrier`, `App`), explicit ATB bindings on indexed `match`es, and 0-generic `decl zfn::{Input, ReturnCheck}` keep inference and projection work bounded.
3. **Preempting `E0275` recursive overflow**: Direct `let`-bound checking on `_block_k::ComputeBlock` and omitting `Eval`/`ArmCheck` on `=> !` arms prevent recursive `CanCall` unfolding from masking real type errors (`bad_let_bound_recursive_preemption.rs` asserts `EXPECT_ABSENT: E0275`).
4. **Dual-solver verification**: The entire workspace (including all 58 failing UI fixtures and all 4 showcases) is tested continuously under **both** the default stable solver and `RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Znext-solver" cargo test --workspace`.
