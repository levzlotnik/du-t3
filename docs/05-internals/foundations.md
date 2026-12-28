# Kernel & Trait-Solver Foundations

The core architectural bet of **`du-t3`** is simple: **do not write a type checker — make `rustc`'s own trait solver the sole soundness kernel.** Every DTT judgement in this chapter bottoms out in a plain Rust trait that `rustc` proves, normalizes, and rejects directly.

---

## 1. Minimal Kernel Philosophy

Traditional dependent-type systems embedded in host languages either run an external checker (splitting the build and trusting two different type worlds) or encode everything with fragile ad-hoc traits that leak implementation details across crates.

In `du-t3`:

- **`crates/du-t3-core`** is a tiny, zero-dependency, hand-written kernel defining:
  - the **7 judgement traits** — `Expr`, `HasEval`, `IsDefEq`, `Type`, `InferType`, `Normalizes`, `OfType` — plus the evaluation alias `Eval<X> = <X as HasEval>::__NF`,
  - the **sealed computation singleton** `Dtt::Evaluator` with its marker supertrait `Dtt::CanCompute` (and the sealed layer markers `Dtt::ComputeBlockLayer`, `Dtt::PiApplyWhere`),
  - **26 global `Dtt::*` marker supertraits** (plus kernel `Dtt::Expr`) classifying every emitted ABI trait,
  - the self-hosted **`Dtt::ExprKind`** meta-domain: **30 relational constructors** + **4 sealed well-formedness predicates**,
  - the purely-syntactic **`Dtt::Below*`** course-of-values primitives (`BelowPairType`, `BelowPair`, `BelowPairProj`, `BelowEntry`, `BelowLookup`),
  - the uniform **`Unit`** domain, the empty **`Void`** domain (`Void::Absurd`), and the `prelude`.
  It is never macro-emitted.
- **`crates/du-t3-macros`** is an untrusted syntax translator: even if the proc-macro emitted malformed code, `rustc` itself rejects every ill-typed term, non-exhaustive match, duplicate arm, rogue constructor, broken equality witness, and non-structural recursive call.
- **`crates/cargo-du-t3`** (`cargo-du-t3`) is a proactive reflection, termination, typed-hole, and UX pass that sits *above* the kernel: it gives crisp `[dtt]` errors and IDE/MCP interactivity without ever weakening `rustc`'s soundness guarantees.

### Plain Stable `rustc` vs. `cargo-du-t3`

| Guarantee | Plain Stable `rustc` (`du-t3-core` + `du-t3-macros`) | Added by `cargo-du-t3` |
|---|---|---|
| Type checking & conversion (`OfType` / `IsDefEq`) | **Enforced** (`E0277`, `E0271`) | Preempted with pretty `[dtt]` diffs + `eval` / `check-eq` |
| Match exhaustiveness & determinism | **Enforced** (`E0046`, `E0119`) | Paste-ready arm synthesis (`suggest-arms`, LSP quick-fixes) |
| Constructor & `zstruct` closure / sealing | **Enforced** (`E0277`, `E0603` on private `seal::Sealed`) | Closed-world audit across rogue `InferType` / `Gate` impls |
| GADT index refinement (ATB bounds) | **Enforced** (`E0271`) | Explicit `missing_atb` check before solver overflow |
| Non-structural recursion in `below`/`BRecOn` | **Rejected at definition time** (`E0277` via `Dtt::BelowLookup`) | Proactive **Size-Change Termination (SCT)** at definition time |
| Named typed holes (`?name`) | **Rejected** (`E0277` — uninhabited `Hole` has no `HasEval`) | Full backwards obligation inference, suggestions, `fill-holes` |
| Totality / termination | Solver recursion limit (`E0275`) at call sites | Proactive **Size-Change Termination (SCT)** at definition time |

---

## 2. The Seven Core Judgement Traits (`crates/du-t3-core/src/lib.rs`)

Every DTT concept in `du-t3` bottoms out in seven traits (plus one alias) re-exported through `du_t3::prelude::*` (`du_t3::setup!();`):

```rust,ignore
/// Syntax: every canonical value, type former, unevaluated application,
/// match arm, attachment, and hole is an `Expr` carrying its syntactic kind.
pub trait Expr {
    type __DttExprKind: Dtt::ExprKind::Value;
}

/// Tier-0 evaluation: reduces an `Expr` to its output `__NF` (unbounded, so
/// bare Rust types like `u32` or `T: Clone` normalize cleanly too).
pub trait HasEval: Expr {
    type __NF;
}

/// The evaluation projection alias.
pub type Eval<X: HasEval> = <X as HasEval>::__NF;

/// Definitional equality: holds iff both sides reduce under `HasEval` to the
/// same type; exposes `<Self as HasEval>::__NF == Eval<Rhs>` as a supertrait.
pub trait IsDefEq<Rhs: HasEval>: HasEval<__NF = Eval<Rhs>> {}
impl<L: HasEval, R: HasEval<__NF = Eval<L>>> IsDefEq<R> for L {}

/// The sort of types: every type evaluates under `HasEval` (open).
pub trait Type: HasEval {}

/// `Expr`-color typing: synthesizes `Self::Type` without evaluating `Self`.
pub trait InferType: Expr {
    type Type: Type;
}

/// Tier-1 typed normalization: infers a `Type` and evaluates to a typed,
/// idempotent normal form (`Eval<Eval<Self>> == Eval<Self>`). Blanket.
/// Subject reduction (`Eval<Self>::Type == T == Self::Type`) is enforced by
/// `OfType<T>`.
pub trait Normalizes:
    InferType + HasEval<__NF: InferType + HasEval<__NF = Eval<Self>>>
{}

/// The polymorphic `Value`-color checking judgement: `Self` is a normalizing
/// term whose syntactic type and evaluated normal form's type are both
/// definitionally equal to `T` (subject reduction). Blanket.
pub trait OfType<T: Type>:
    Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>
{}
```

### Design Invariants of the Seven Judgements

1. **Separation of `Expr` and `HasEval`**: Classifying syntax (`<T as Expr>::__DttExprKind`) never triggers evaluation (`<T as HasEval>::__NF`). That lets `cargo-du-t3` discover and classify every domain, constructor, application, match, block, struct literal, attachment, and `?name` hole in **one pass** over `tcx.all_impls(Expr)` — even when a crate contains unfinished holes or ill-typed evaluation obligations.
2. **Acyclic Tier-0 `HasEval`**: Leaving `__NF` unbounded allows `zfn`s and `decl zfn`s to return ordinary Rust types (`u32`, `&'a str`, `Option<T>`) alongside DTT terms without fake wrappers or cyclic solver recursion.
3. **Arity-1 `IsDefEq<Rhs>`**: Elaborating `HasEval<__NF = Eval<Rhs>>` directly as a supertrait hands `rustc`'s solver normalized equality in any `where` clause; the blanket `impl` discharges it whenever both sides agree.
4. **Tier-1 `Normalizes` is blanket**: Any expression that infers a type and evaluates idempotently (`Eval<Eval<X>> == Eval<X>`) to a typed normal form *automatically* satisfies `Normalizes` — no per-domain bookkeeping, and no nested `<Self as InferType>::Type` projection cycle under the trait solver.
5. **`OfType<T>` enforces subject reduction with one uniform surface bound**: users write only `X: OfType<T>`; the blanket `impl` reduces it to `Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>`, checking that both the syntactic type and the normal form's type are definitionally equal to `T`.
6. **Every judgement carries `#[diagnostic::on_unimplemented]`** with a surface-framed message, label, and a note pointing unfinished `?name` holes at `cargo du-t3 list-holes` / `cargo du-t3 fill-holes` — pure `rustc`, no driver required.

### The Sealed Computation Singleton (`Dtt::Evaluator` / `Dtt::CanCompute`)

```rust,ignore
mod compute_seal {
    pub trait Sealed {}
}

/// Sealed kernel singleton evaluating every `{Expr}__CanCall` judgement.
pub struct Evaluator;
impl compute_seal::Sealed for Evaluator {}

/// Sealed marker supertrait for every `{Expr}__CanCall` computation trait.
pub trait CanCompute: compute_seal::Sealed {}
impl CanCompute for Evaluator {}

/// Sealed marker for `_block_k::_Let_d` topological-frontier layer traits.
pub trait ComputeBlockLayer: CanCompute {}
impl ComputeBlockLayer for Evaluator {}

/// Sealed marker for `decl zfn` `intro::__ApplyWhere` precondition carriers.
pub trait PiApplyWhere: CanCompute {}
impl PiApplyWhere for Evaluator {}
```

Every computation judgement (`Fn__CanCall`, `Arm*__CanCall`, `Block__CanCall`, `_Let_d`, `Match__CanCall`, `App__CanCall`, `__ApplyWhere` carriers, no-op `Ctor__CanCall` markers) is a subtrait of `Dtt::CanCompute` (while `decl zfn` argument carriers `__Arg_k` inherit the blanket `Dtt::PiArg` marker), and **only `Dtt::Evaluator` implements `Dtt::CanCompute`**. Evaluation therefore never escapes the kernel: a user crate cannot forge an evaluator, and `cargo-du-t3` can identify every computation trait by one `DefId`.

---

## 3. The `Dom::{Term, Expr, Value}` NbE System & `flip_value_eq`

Users write **only `Dom::Value`** inside `du_t3::program!`: `Dom::Value`, `OfType<T>`, `Type`, `:=`, `Eval<L> = R`. The macro translates items, bounds, `where` clauses, and projections across three judgements:

- **`Dom::Term`** — lazy syntactic formation, zero evaluation (`InferType`),
- **`Dom::Expr`** — normalizable expressions (`Dtt::Expr + Term + HasEval<__NF: Value>`),
- **`Dom::Value`** — sealed evaluated normal forms (`Dtt::Value + Elim + HasEval<__NF = Self> + Gate`, mono-safe; used on constructors, matchers, `__CanCall`, positional domain params, and runtime structs).

Every domain mints the three blanket NbE judgements:

```rust,ignore
pub trait Term: Dtt::Term + Intro + InferType<Type: IsDefEq<AsType>> {}
pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}
pub trait Value: Dtt::Value + Elim + HasEval<__NF = Self> + formation::Gate {}
```

### `flip_value_eq` — Directional Index Normalization

For indexed domains, the equality between the *surface* index expression `E` and the *evaluated* index `Eval<Self>::Idx` must never place two `HasEval::__NF` bounds on the same type (`E0284`). The fix — **`flip_value_eq`** — puts the directional normalization on `Term`, and the user-facing ATB on the normal-form projection for `Expr` positions:

```rust,ignore
// On `Dom::Term`: syntactic index equality, no evaluation of Self.
N: IsDefEq<<Eval<Self> as Intro<...>>::N>

// Surface bound `V: Dom::Value<T, N := E>` translates to:
//   in `Expr` mode (`RawValue`): V: Dom::Expr<T, __NF: Dom::Value<T, N: IsDefEq<E>>>
//   in `Value` mode (`Canonical`): V: Dom::Value<T, N: IsDefEq<E>>
```

`IsDefEq` normalizes `Eval<L> ↦ Eval<R>`, so `Eval<V::Idx> ↦ Eval<Eval<V>::Idx> ↦ Eval<E>` resolves with exactly one `HasEval::__NF` bound on each type — zero `E0284`, on both solvers.

### The 4-Mode Bound Translator (`analyze/bounds.rs`)

| Surface bound | `Weak` (`Term`) | `RawValue` (`Expr`, `flip_value_eq`) | `Canonical` (`Value`, ctor/arm/`__CanCall`) |
|---|---|---|---|
| `Dom::Value<P...>` | `Dom::Term<P...>` | `Dom::Expr<P...>` | `Dom::Value<P...>` |
| `Dom::Value<P, I = E>` | `Dom::Term<P, I: IsDefEq<E>>` | `Dom::Expr<P, __NF: Dom::Value<P, I: IsDefEq<E>>>` | `Dom::Value<P, I: IsDefEq<E>>` |
| `OfType<T>` | `InferType<Type: IsDefEq<T>>` | `OfType<T>` | `OfType<T> + HasEval<__NF = Field>` |
| `Type` / plain Rust | verbatim (Rule 3 strips Rust conjuncts paired with `OfType<...::AsType>`) | verbatim | verbatim (Rule 3 + sibling `IsDefEq` stripped on `Value`) |

A fourth mode, `Verbatim`, preserves the written judgement (`Value` / `Expr` / `Term`).

### Three Load-Bearing Color Rules

- **Rule A — Color-crossing on `impl InferType`**: parameters only used in the value body weaken to `Term`; parameters appearing in a *type* (return `AsType<..., P>`, sibling `IsDefEq<...P...>`, or `where IsDefEq`) stay `Value`.
- **Rule B — Non-vacuity on `ArmCheck` / `_ReturnCheck`**: never assume `#expr: OfType<T>` on `_ReturnCheck`; `type _Ret: OfType<T>` / `Arm*__CanCall::__Dtt_Arm_Out` forces `rustc` to prove the declared domain and index bounds at definition time.
- **Rule C — `flip_value_eq` directional normalization**: never place two `HasEval::__NF` bounds on the same type (`E0284`).

---

## 4. The `#15` Evaluation ABI (`Can` / `DirElim` / `ArmCC` / `LocAll`)

Every clause function evaluates through four locked axes:

1. **Axis A (`Value`-headed `__CanCall`)**: every `zfn` emits `pub trait Fn__CanCall<ValArgs...>: Dtt::CanCompute { type __Dtt_Out: OutVal; }` taking **evaluated `Dom::Value`** arguments. `impl HasEval for Fn<ExprArgs...>` is the single `Expr → Value` bridge (`Dtt::Evaluator: Fn__CanCall<Eval<ExprArgs>...>`).
2. **Axis B (`DirectElim`)**: `impl Fn__CanCall for Dtt::Evaluator` on a top-level `match` evaluates `<Scrut as Dom::Elim>::Rec<Matcher<...>>: HasEval<__NF: OutCanon>` directly. Because `Scrut` is a rigid generic parameter, the eliminator projection stays rigid in `ParamEnv` and clears default `recursion_limit = 128` on both solvers.
3. **Axis C (`ArmCanCall`)**: every computing arm emits `Arm<Ctor>__CanCall<Caps..., Fields..., [IHs...]>: Dtt::CanCompute + BodyCanCalls { type __Dtt_Arm_Out: OutCanon; }` (with `#[diagnostic::on_unimplemented]`), bundling all arm-body computations into supertraits. Named `?name` holes inside an arm include the `IH_*` hypotheses in `Arm*__CanCall`.
4. **Axis D (`LocalAll`)**: every direct `zfn`, `Arm*__CanCall`, `_Let_d`, `Block__CanCall`, and `Match__CanCall` lifts callee `Sub__CanCall<...>` bounds onto `Self` (supertraits, `impl` `where`, and `Sub__LocalEval<Self, ...>` in the `impl` RHS). Because `Self` is rigid inside traits and `ParamEnv` matches `Self`, goals never fall back to global impls or hit shadowing.

### Emitted `zfn` Shape (`TNat::Add<Self, M>`)

```rust,ignore
pub struct Add<__Self, M>(PhantomData<fn() -> (__Self, M)>);
pub use __du_t3_compute_Add::AsTerm as Add__Lambda;
pub use __du_t3_compute_Add::__CanCall as Add__CanCall;
pub use __du_t3_compute_Add::__LocalEval as Add__LocalEval;

pub mod __du_t3_compute_Add {
    // 1. Expr color: syntactic type formation
    impl<__Self: TNat::Term, M: TNat::Term> InferType for Add<__Self, M> {
        type Type = TNat::AsType;
    }

    // 2. Value-headed call judgement
    #[diagnostic::on_unimplemented(message = "cannot evaluate `Add<{__Self}, {M}>`")]
    pub trait __CanCall<__Self: TNat::Value, M: TNat::Value>: Dtt::CanCompute {
        type __Dtt_Out: TNat::Value;
    }

    pub type __LocalEval<
        __E: __CanCall<__Self, M>,
        __Self: TNat::Value,
        M: TNat::Value,
    > = <__E as __CanCall<__Self, M>>::__Dtt_Out;

    // 3. DirectElim dispatch on rigid `__Self`
    impl<__Self: TNat::Value, M: TNat::Value> __CanCall<__Self, M> for Dtt::Evaluator
    where
        <__Self as TNat::Elim>::Rec<_match_0::Matcher<M>>: HasEval<__NF: TNat::Value>,
    {
        type __Dtt_Out = Eval<<__Self as TNat::Elim>::Rec<_match_0::Matcher<M>>>;
    }

    // 4. Expr -> Value bridge
    impl<__Self: TNat::Expr, M: TNat::Expr> HasEval for Add<__Self, M>
    where
        Dtt::Evaluator: __CanCall<Eval<__Self>, Eval<M>>,
    {
        type __NF = <Dtt::Evaluator as __CanCall<Eval<__Self>, Eval<M>>>::__Dtt_Out;
    }
}
```

External computational items are imported with **kind-tagged `use`** (`use Path::Fn is zfn;`, `use Path::Ctor is ctor;`, `use Path::Sig is decl zfn;`, `use Path::Dom is zenum;`, `use Path::Rec is zstruct;`) or registered already-in-scope via **`extern`** (`extern Path::Fn is zfn;`, `extern Rec is zstruct;`, `extern Sig is decl zfn;` — full grammar in [macro-compiler.md](macro-compiler.md)); constructors keep unconditional deep-NbE `impl HasEval` plus no-op `Ctor__CanCall: Dtt::CanCompute` markers, because wrapping an external constructor in `<Self as Ctor__CanCall>::__Dtt_Out` would create an unnormalized `ParamEnv` projection that fails matching (`E0271`/`E0277`).

---

## 5. Uniform Module Convention, Domain ABI & Sealing

The **"U"** in **`du-t3`** (**Dependent *Uniform* Type Theory in Traits**) means **Rust's module system itself participates in sealing, lexical scoping, computation, and cross-crate reflection.** Every DTT domain and every computational step mints a Rust `pub mod` obeying one of the uniform conventions pinned in `du-t3-macros/src/convention.rs`:

| Module Kind | Minted Module Path | Role | Key Items |
|---|---|---|---|
| **`zenum`** | `pub mod Dom` | Closed inductive type / GADT | `{formation, intro, elim::{small, large}, conv}`, `Term`/`Expr`/`Value`, `Intro`, `Ctor`s + `Ctor__CanCall`/`Ctor__Lambda`, attached `impl zenum Dom` items, `below` (recursive domains) |
| **`zstruct`** | `pub mod Dom` | Dependent record + runtime carrier | `{formation, intro, elim::{small, large}, conv}`, `Interface`, `Data<..., I>`, `Term`/`Expr`/`Value`, `AsDynTrait`, attached `impl zstruct Dom` items, field projections |
| **`decl zfn`** | `pub mod Sig` | First-class dependent Pi type | `formation::{AsType, Gate}`, `intro::{__Arg_k, __ApplyWhere, Interface, Intro, Lambda}`, `Value::__PiInterface`, `App`, `App__CanCall`, `App__LocalEval` |
| **`zfn`** | bare `pub struct Fn<...>` + hidden `pub mod __du_t3_compute_Fn` | Clause function & lexical root | `AsTerm`, `__CanCall`, `__LocalEval` (re-exported as `Fn__Lambda`/`Fn__CanCall`/`Fn__LocalEval`), `_ReturnCheck`, plus child `_match_k` / `_block_k` / `_struct_k` / `holes` modules |
| **Match cascade** | `pub mod _match_k` | Lazy branch elimination & capture scope | `Input`, `MatchAsType`, `Motive`, `Matcher<Caps...>`, `Arm{Ctor}<Caps..., Fields...>`, `Arm*__CanCall`, `ArmCheck`, nested `Match` + `Match__CanCall` + `Match__LocalEval` carriers |
| **Compute block** | `pub mod _block_k` | Sequential `let` bindings & lexical scope | `Block<Caps...>`, topological-frontier `_Let_0.._Let_d: Dtt::ComputeBlockLayer`, `Block__CanCall` (`type __Dtt_Block_Out`), `Block__LocalEval` |
| **Struct literal** | `pub mod _struct_k` | Anonymous inline `zstruct` witness | `Carrier<Caps...>` implementing `Dom::Interface<Args...>` |
| **Pi motive** | `pub mod _pi_motive` | `RecStrategy::PiMotive` synthesized signature | Full `decl zfn` ABI reusing `emit::domain::emit_decl_zfn`; `_match_0` gets `OuterMotive`, `Step_<Ctor>` + `Step_<Ctor>__CanCall` + `Lam_<Ctor>`, `OuterMatcher` |
| **Course-of-values** | `pub mod below` (inside recursive `zenum`s) | Lean-exact `below` / `brecOn.go` / `brecOn` | `MotiveFamily: Dtt::BelowMotiveFamily`, `BelowLargeMatcher<M>`, `Below<M, P>`, `BRecMotive<M>`, `BRecStep: Dtt::BRecStep`, `BRecMatcher<F>`, `BRecOnGo`, `BRecOn` |
| **Named typed hole** | `pub mod holes { pub mod <name> }` | Uninhabited hole carrier scoped to owner `zfn` | `Hole<Caps...>` tagged with `Dtt::ExprKind::Hole<super::super::AsTerm, Enclosing>` |

### Recursive Module Nesting Inside `zfn`

`zfn` emission never flattens nested expressions into one module — it **recursively nests Rust `pub mod`s** 1-to-1 with the lexical tree of the `zfn` body, forwarding scope depth-invariantly via `use super::__fn::*; use super::__scope; use super::__fn;`:

```mermaid
flowchart TD
    fn["<code>pub struct Add</code><br/><code>__du_t3_compute_Add</code> · <code>__CanCall</code> · <code>__LocalEval</code>"]
    m0["<code>pub mod _match_0</code> (outer <code>match N</code>)<br/><code>Matcher</code> · <code>ArmZero</code> · <code>ArmSucc</code>"]
    s_zero["<code>pub mod _struct_0</code> (literal in <code>Zero</code> arm)<br/><code>Carrier</code> (<code>impl Config::Interface</code>)"]
    b0["<code>pub mod _block_0</code> (<code>{ let Twice = ...; ... }</code> in <code>Succ</code> arm)<br/><code>Block</code> · <code>_Let_0.._Let_d</code> · <code>Block__CanCall</code>"]
    m1["<code>pub mod _match_1</code> (inner <code>match M</code> in block tail)<br/><code>Match</code> · <code>Match__CanCall</code> · <code>Matcher</code> · <code>Arm*</code>"]

    fn --> m0
    m0 --> s_zero
    m0 --> b0
    b0 --> m1
```

*(Named typed holes stay flat per function under `Fn::holes::<name>` so `?name` paths are unique within `Fn`, while their `Dtt::ExprKind::Hole<super::super::AsTerm, Enclosing>` tag points directly at the exact nested `MatchArm`, `Matcher`, `PiMotiveStep`, `BRecStepImpl`, `Block`, `Match`, `ZfnApp`, or `StructCarrier` carrier.)*

### The Uniform Domain Positions (`{formation, intro, elim, conv}`)

Every domain — hand-written in `du-t3-core` (`Unit`, `Void`, `Dtt::ExprKind`) or emitted by `du_t3::program!` — obeys the exact same layout:

```mermaid
flowchart TD
    subgraph formation ["formation"]
        sealed["<code>seal::Sealed</code> (<code>pub(super)</code>)"]
        gate["<code>Gate&lt;...&gt;: Sealed</code>"]
        astype["<code>AsType&lt;...&gt;: Expr + HasEval + Type</code>"]
        sealed --> gate
    end

    subgraph intro ["intro"]
        ctor["<code>Ctor</code> / <code>Data&lt;..., I&gt;</code> / <code>Lambda&lt;..., I&gt;</code><br/><code>impl Sealed + Gate + Expr + InferType + Intro</code>"]
    end

    subgraph elim ["elim::{small, large}"]
        motive["<code>Motive: Dtt::{Small,Large}Motive { type At&lt;P&gt;: Type | LargerType }</code>"]
        matcher["<code>Matcher: Dtt::{Small,Large}Matcher { type Motive; arms... }</code>"]
        elimt["<code>Elim: Dtt::{Small,Large}Eliminator { type Rec&lt;M&gt; }</code>"]
        motive --> matcher
        matcher --> elimt
    end

    subgraph conv ["conv"]
        beta["<code>impl elim::small::Elim / elim::large::Elim for Ctor/Data/Lambda</code><br/><code>type Rec&lt;M&gt; = M::{Ctor}</code>"]
    end

    colors["<code>Term</code> / <code>Expr</code> / <code>Value</code><br/>(blanket NbE judgements)"]

    ctor -. "implements" .-> sealed
    ctor -. "infers" .-> astype
    ctor --> beta
    beta -. "implements" .-> elimt
    gate --> colors
    astype --> colors
```

### Cross-Crate Sealing, Kernel Domains & Non-Vacuity Teeth

- **Sealing**: `formation::seal` is `pub(super)` — visible inside `pub mod Dom`, completely private everywhere else. Forging `impl Dom::formation::Gate for Rogue {}` fails with **`E0277`** (`Rogue: seal::Sealed` unsatisfied); attempting to name `Dom::formation::seal::Sealed` fails with **`E0603`** (private module).
- **Kernel domains**: `Unit` (`crates/du-t3-core/src/unit.rs`, full expanded `zenum Unit { Tt }` MLTT ABI with `elim::{small, large}`) and `Void` (`crates/du-t3-core/src/void.rs`, empty `zenum Void {}` + `pub type Absurd<T: Type, V: Expr> = <Eval<V> as elim::small::Elim>::Rec<AbsurdMatcher<T>>`, proving *ex falso quodlibet* — `Absurd<T, V>: OfType<T>` — with zero `unsafe`).
- **Non-vacuity teeth (`crates/du-t3-core/src/teeth.rs`)**: `#[cfg(test)]` compile-time assertions pinning the seven judgements, the `Unit`/`Void` domain contracts, the 30-constructor `Dtt::ExprKind` with all four sealed predicates, and zero-collision projection of `Out`/`Kind` associated types; plus corpus UI fixtures (`nonvacuity_wrong_assert_eq.rs`, `rogue_gate_cross_crate.rs`, `seal_path_private.rs`, `pi_rogue_canonical_gate.rs`) guard against accidentally vacuous trait bounds.

---

## 6. Self-Hosted Reflection: 30 `ExprKind`s, 4 Sealed Predicates, 27 Markers

`cargo-du-t3` discovers every DTT struct and trait across an entire Cargo dependency graph **strictly through `rustc`'s trait system — never by string-matching item, trait, or module names**.

### The 30 Relational Constructors of `Dtt::ExprKind` (`crates/du-t3-core/src/dtt/expr_kind/intro.rs`)

| # | `Dtt::ExprKind` Constructor | Tagged Struct (`Self`) | Relational Type Arguments |
|---|---|---|---|
| 1 | `Zenum` | `{Dom}::AsType<...>` | — |
| 2 | `ZenumCtor<Of>` | `{Dom}::{Ctor}<...>` | `Of`: `Expr<__DttExprKind = Zenum>` |
| 3 | `Zstruct` | `{Dom}::AsType<...>` | — |
| 4 | `ZstructData<Of>` | `{Dom}::Data<..., I>` | `Of`: `Expr<__DttExprKind = Zstruct>` |
| 5 | `Pi` | `{Sig}::AsType<...>` | — |
| 6 | `PiLambda<Of>` | `{Sig}::Lambda<..., I>` | `Of`: `Expr<__DttExprKind = Pi>` |
| 7 | `Zfn` | `__du_t3_compute_<Fn>::AsTerm` | — |
| 8 | `ZfnApp<Fn>` | `{Fn}<Args...>` | `Fn`: `Expr<__DttExprKind = Zfn>` |
| 9 | `PiApp<Sig>` | `{Sig}::App<...>` | `Sig`: `Expr<__DttExprKind = Pi>` |
| 10 | `Motive<Dom>` | `_match_k::Motive` / `Void::AbsurdMotive` | `Dom`: `IsDomainKind` |
| 11 | `Matcher<Dom, Of>` | `_match_k::Matcher` / `Void::AbsurdMatcher` | `Dom`: `IsDomainKind`, `Of`: `IsMotiveKind<Dom>` |
| 12 | `MatchArm<Dom, M, Of>` | `_match_k::Arm{Ctor}<...>` | `Dom`: `IsDomainKind`, `M`: `IsMotiveKind<Dom>`, `Of`: `IsMatcherKind<Dom, M>` |
| 13 | `StructCarrier<Of>` | `_struct_k::Carrier<...>` | `Of`: `Expr<__DttExprKind = Zstruct>` |
| 14 | `Block<In>` | `_block_k::Block<...>` | `In`: `Expr<__DttExprKind = Zfn>` |
| 15 | `Match<In>` | `_match_k::Match<...>` (nested match carrier) | `In`: `Expr<__DttExprKind = Zfn>` |
| 16 | `PiMotiveStep<Dom, M, Of>` | `_match_0::Step_<Ctor><...>` | `Dom`: `IsDomainKind`, `M`: `IsMotiveKind<Dom>`, `Of`: `IsMatcherKind<Dom, M>` |
| 17 | `PiMotiveLam<Sig, Fn>` | `_match_0::Lam_<Ctor><...>` | `Sig`: `Pi`, `Fn`: `Zfn` |
| 18 | `InternalType` | `MatchAsType`, `TypeSort` (synthetic `Type`-sort formers only) | — |
| 19 | `Hole<In, Enclosing>` | `<zfn>::holes::<name>::Hole<Caps...>` | `In`: `Zfn`, `Enclosing`: `IsHoleEnclosingKind` |
| 20 | `SortBump<Dom>` | `elim::large::SortBump<...>` | `Dom`: `IsDomainKind` |
| 21 | `SortWrap<Dom>` | `elim::large::SortWrap<..., OutTy>` | `Dom`: `IsDomainKind` |
| 22 | `DefaultMotive<Dom>` | `elim::large::DefaultMotive<...>` | `Dom`: `IsDomainKind` |
| 23 | `BelowLargeMatcher<Dom>` | `below::BelowLargeMatcher<M>` | `Dom`: `Expr<__DttExprKind = Zenum>` |
| 24 | `BRecMotive<Dom>` | `below::BRecMotive<...>` | `Dom`: `Zenum` |
| 25 | `BRecMatcher<Dom>` | `below::BRecMatcher<F>` | `Dom`: `Zenum` |
| 26 | `BelowMotiveFamily<Dom, M>` | `_match_k::MotiveFam<...>` | `Dom`: `Zenum`, `M`: `Motive<Dom>` |
| 27 | `BRecStepImpl<Dom, M>` | `_match_k::StepImpl<...>` | `Dom`: `Zenum`, `M`: `Motive<Dom>` |
| 28 | `BelowPairType` | kernel `Dtt::BelowPairType<A, B>` | — |
| 29 | `BelowPair` | kernel `Dtt::BelowPair<Fst, Snd>` | — |
| 30 | `BelowEntry` | kernel `Dtt::BelowEntry<SubTerm, Ans>` | — |

### The Four Sealed Well-Formedness Predicates

- **`IsDomainKind`**: implemented only for `Zenum`, `Zstruct`, and `Pi` (the three domain type formers).
- **`IsMotiveKind<Dom>`**: implemented only for `Motive<Dom>`, `DefaultMotive<Dom>`, and `BRecMotive<Dom>`.
- **`IsMatcherKind<Dom, M>`**: implemented only for `Matcher<Dom, M>` and `BRecStepImpl<Dom, M>`.
- **`IsHoleEnclosingKind`** — the **8** expression kinds that can directly enclose a named typed hole: `ZfnApp<Fn>`, `MatchArm<Dom, M, Of>`, `Matcher<Dom, Of>`, `BRecStepImpl<Dom, M>`, `Block<In>`, `Match<In>`, `PiMotiveStep<Dom, M, Of>`, and `StructCarrier<Of>`.

### The 26 Global `Dtt::*` Marker Supertraits + Kernel `Dtt::Expr` (`crates/du-t3-core/src/dtt/mod.rs`)

**3 sealed** (implemented only for `Dtt::Evaluator`, via the private `compute_seal`): `CanCompute`, `ComputeBlockLayer`, `PiApplyWhere`.

**23 blanket** (`impl<T: ?Sized> Dtt::* for T {}` — zero burden on user code, while letting `cargo-du-t3` classify every DTT trait via `explicit_supertrait_def_ids`):

| # | Marker | Subtraits Carrying This Supertrait | Owning Module |
|---|---|---|---|
| 1 | `Intro` | `{Dom}::intro::Intro` (all domains + `ExprKind`) | `{Dom}` |
| 2 | `Elim` | `{Dom}::elim` eliminators | `{Dom}` |
| 3 | `SmallEliminator` | `{Dom}::elim::small::Elim` | `{Dom}` |
| 4 | `LargeEliminator` | `{Dom}::elim::large::Elim` | `{Dom}` |
| 5 | `Term` | `{Dom}::Term` | `{Dom}` |
| 6 | `Value` | `{Dom}::Value` | `{Dom}` |
| 7 | `Motive` | `elim::{small,large}::Motive` | `{Dom}` |
| 8 | `SmallMotive` | `elim::small::Motive` | `{Dom}` |
| 9 | `LargeMotive` | `elim::large::Motive` | `{Dom}` |
| 10 | `Matcher` | `elim::{small,large}::Matcher` | `{Dom}` |
| 11 | `SmallMatcher` | `elim::small::Matcher` | `{Dom}` |
| 12 | `LargeMatcher` | `elim::large::Matcher` | `{Dom}` |
| 13 | `LargerType` | `elim::large::LargerType` | `{Dom}` |
| 14 | `LargeInfer` | `elim::large::LargeInfer` | `{Dom}` |
| 15 | `Interface` | `zstruct` `intro::Interface` | `{Dom}` |
| 16 | `PiInterface` | `decl zfn` `intro::Interface` | `{Sig}` |
| 17 | `PiArg` | `decl zfn` `intro::__Arg_k` | `{Sig}` |
| 18 | `ComputeBlock` | `_block_k::Block__CanCall` | `_block_k` |
| 19 | `MatchInput` | `_match_k::Input` | `_match_k` |
| 20 | `ArmCheck` | `_match_k::ArmCheck` | `_match_k` |
| 21 | `ReturnCheck` | `zfn::_ReturnCheck` | `{Fn}` |
| 22 | `BelowMotiveFamily` | recursive domain's `below::MotiveFamily` | `below` |
| 23 | `BRecStep` | recursive domain's `below::BRecStep` | `below` |

(Plus kernel `Dtt::Expr` marking `{Dom}::Expr`, and the 3 sealed markers above: `CanCompute` — every `{Expr}__CanCall` computation trait; `ComputeBlockLayer` — every `_block_k::_Let_d` layer; `PiApplyWhere` — every `decl zfn` `intro::__ApplyWhere` precondition carrier. Total: **26** global `Dtt::*` markers + kernel `Dtt::Expr`.)

---

## 7. Course-of-Values Primitives (`Dtt::Below*`)

Lean 4's `Nat.below` / `brecOn.go` / `brecOn` recursion scheme is reproduced 1-to-1 on purely-syntactic kernel primitives (`crates/du-t3-core/src/dtt/mod.rs`):

| Primitive | Role |
|---|---|
| `BelowPairType<A, B>` (`ExprKind::BelowPairType`) | Lean-style `PProd A B` pair *type*; `HasEval` normalizes componentwise; `Type` for `A, B: Type`. |
| `BelowPair<Fst, Snd>` (`ExprKind::BelowPair`) | Purely-syntactic `PProd.mk fst snd` inferring `BelowPairType<Fst::Type, Snd::Type>` with **zero `Normalizes` bounds** on either component; **lazy head evaluation**: `impl HasEval { type __NF = Eval<Fst>; }` leaves the unused course-of-values thunks completely unevaluated. |
| `BelowPairProj` | Syntactic projections `.1` (`Fst`) / `.2` (`Snd`) carrying exact inferred types (`FstTy`, `SndTy`) with zero type parameters. |
| `BelowEntry<SubTerm, Ans>` (`ExprKind::BelowEntry`) | Tags one `Below` table entry with the exact strict sub-term it represents. |
| `BelowLookup<Target>` | The **trap sink**: `impl BelowLookup<Target> for BelowPair<BelowEntry<Target, Ans>, Rest>` only. Unsatisfied (`E0277` at definition time, with a dedicated `#[diagnostic::on_unimplemented]` message) whenever a recursive call targets a non-smaller term (`Zero`, `Succ<K>`, or `Succ<Succ<K>>` inside a `Succ<K>` arm). |

Every recursive `zenum` emits `pub mod below` (`emit/domain/zenum/below.rs`) — `MotiveFamily: Dtt::BelowMotiveFamily`, `BelowLargeMatcher<M>`, `Below<M, P>`, `BRecMotive<M>`, `BRecStep: Dtt::BRecStep`, `BRecMatcher<F>`, `BRecOnGo`, `BRecOn` — built 100% on `elim::large::Elim` + `elim::small::Elim` + `Unit::AsType`/`Unit::Tt` + the `Dtt::Below*` primitives: zero `Normalizes` bounds, zero fake `BelowAsType`, zero per-ctor helper traits. It supports linear (`HalfCeil`, `VecPairSum`), branching (`TreeGrandchildSum`), and 2-step large elimination (`FibType<N>: Type` via `LargeBelow`).

---

## 8. Topological-Frontier Compute Blocks (`_Let_d: Dtt::ComputeBlockLayer`)

Neither a flat `Block__CanCall` nor a concrete `ComputeBlock::Return: HasEval` bound works:

1. **Flat `Block__CanCall`**: a trait's supertrait list cannot project its own associated types (`E0391`), and inlining earlier `let` RHSes into downstream supertraits causes `2^N` blowup on diamond DAGs.
2. **Concrete `<Block<Caps> as ComputeBlock<Caps>>::Return: HasEval`**: unlike a rigid generic scrutinee, `Block<Caps>` is concrete, so `rustc` normalizes `Block<Caps>::Return` in goals — missing unnormalized `ParamEnv` (`E0277`) and eagerly substituting every `Self::X_i` back into a `2^N` type tree.

The emitted shape (`lower/carrier.rs` + `emit/cascade/carrier.rs`) groups **rigid** `let` bindings (those with at least one `__CanCall` supertrait) by **topological frontier** — DAG critical-path depth `level(X) = 1 + max_{Y ∈ deps(X)} level(Y)`, scanning RHS, type bound, and cancalls, propagating transitive rigid deps through inlined non-rigid `let`s, and bumping on shadowed names:

```rust,ignore
/// Frontier 0: all rigid `let`s depending only on captures.
pub trait _Let_0<Caps: CanonBounds>:
    Dtt::ComputeBlockLayer + CalleeA__CanCall<...> + CalleeB__CanCall<...>
{
    type S0: Dom0::Value;
    type S1: Dom1::Value;
}
impl<Caps: CanonBounds> _Let_0<Caps> for Dtt::Evaluator
where
    Self: CalleeA__CanCall<...> + CalleeB__CanCall<...>,
{
    type S0 = CalleeA__LocalEval<Self, ...>;
    type S1 = CalleeB__LocalEval<Self, ...>;
}

/// Frontier d: all rigid `let`s with max dependency depth `d - 1`.
pub trait _Let_1<Caps: CanonBounds>:
    Dtt::ComputeBlockLayer
    + _Let_0<Caps>
    + CalleeC__CanCall<<Self as _Let_0<Caps>>::S0, <Self as _Let_0<Caps>>::S1>
{ /* ... */ }

pub trait Block__CanCall<Caps: CanonBounds>:
    _Let_last<Caps> + Dtt::ComputeBlock + Tail__CanCall<...>
{
    /* non-rigid `let` assoc types (constructors/projections) */
    type __Dtt_Block_Out: RetCanonBound;
}
```

- **Complexity**: O(N) diamond sharing (rigid `<Self as _Let_k>::X` stops eager normalization) and **O(DAG critical-path depth)** supertrait chain (`MulAddBits`'s 37 `let`s collapse to 10 frontier traits `_Let_0`..`_Let_9`, compiling in <1s under default `recursion_limit = 128` on both solvers).
- **Dependent intermediate `let` indices**: earlier `let`s referenced inside a downstream **`let` index bound** are substituted transparently in index bounds (`subst_let_bound` + `ret_canon_bound_for_cancall`), while keeping `type K: TNat::Value;` on `_Let_0` (non-vacuous bound check) and rigid `<Self as _Let_d>::X` in value positions.

---

## 9. The `#10` Pi ABI (`decl zfn`, `impl zfn`)

`decl zfn` mirrors the `zenum`/`zstruct` parameter-vs-index split (required because GAT impl bodies are checked under the trait's `ParamEnv`, where `Self::T` inside a trait generic argument like `TVec::Value<Self::T>` is not normalized):

- **Parameters `{ TArgs... }`** (uniform) are generic parameters on `Interface<TArgs...>`, `Intro<TArgs...>`, `Lambda<TArgs..., I>`, `Term<TArgs...>`, `Expr<TArgs...>`, `Value<TArgs...>`, `App<TArgs..., F, IArgs...>`, `App__CanCall`, and `App__LocalEval`.
- **Indices `: <Indices...>`** (applied) are associated types on `Interface` / `Intro` (with `flip_value_eq` on `Expr`), appearing only inside `IsDefEq<Self::Idx>`.

Cross-crate attachment carriers (`emit/domain/pi.rs`): every non-indexed `decl zfn` emits blanket argument-bound carriers **`__Arg_k: Dtt::PiArg`** and a precondition carrier **`__ApplyWhere: Dtt::PiApplyWhere`** so `impl zfn` works across crates with zero repeated bounds, zero leaked `Dtt::Evaluator: ...__CanCall`, and zero `macro_rules!`:

```rust,ignore
pub mod intro {
    pub trait __Arg_0<T: Type>: Dtt::PiArg + TVec::Value<T> {}
    impl<T: Type, __X: TVec::Value<T>> __Arg_0<T> for __X {}

    pub trait __ApplyWhere<T: Type, V1: __Arg_0<T>, V2: __Arg_1<T, V1>>:
        Dtt::PiApplyWhere + TNat::Add__CanCall<Eval<V1::N>, Eval<V2::N>>
    {}
    impl<T: Type, V1: __Arg_0<T>, V2: __Arg_1<T, V1>> __ApplyWhere<T, V1, V2> for Dtt::Evaluator
    where
        Self: TNat::Add__CanCall<Eval<V1::N>, Eval<V2::N>>,
    {}

    pub trait Interface<T: Type>: Dtt::PiInterface + Dtt::Expr {
        type Apply<V1: __Arg_0<T>, V2: __Arg_1<T, V1>>:
            TVec::Term<T, N: IsDefEq<TNat::Add<V1::N, V2::N>>>
        where
            Dtt::Evaluator: __ApplyWhere<T, V1, V2>;
    }
    pub struct Lambda<T, I>(PhantomData<fn() -> (T, I)>); // ExprKind::PiLambda, sealed
}

pub trait Value<T: Type>: Dtt::Value + Intro<T> + HasEval<__NF = Self> + Gate {
    type __PiInterface: Interface<T>;
}
```

Application reuses the `#15` mechanism (rigid `F`, same as `DirectElim`): `App__CanCall<T, F, V1, V2>: Dtt::CanCompute` with `__Dtt_Out` bounded by the codomain, `impl ... for Dtt::Evaluator` requiring `<<F as Value<T>>::__PiInterface as Interface<T>>::Apply<V1, V2>: HasEval<__NF: ...>`, and the `App__LocalEval<...>` projection alias. Attachments (`impl zfn Sig { ... } for Target;`) require at least one of `Sig` or `Target` to be local to the `program!` block and emit `impl Sig::Interface<...> for Target__Lambda`; the standard library ships `TFn`, `TFn2`, `TList::{Map, Foldl, Foldr}`, `TVec::{Map, Foldl, Foldr}`, `TOption::Map`, and `TResult::{Map, MapErr}`.

**Pi-valued motives**: every 1-step changing-argument recursive `zfn` (`TNat::{Sub, Cmp, Min, Max}`, `TVec::{Zip, Index}`) lowers through `RecStrategy::PiMotive` into a synthesized `_pi_motive` signature whose `App` replaces every recursive self-call (`OuterMotive` → `Step_<Ctor>` + `Lam_<Ctor>` → `OuterMatcher`) — **zero self-calls** by construction.

---

## 10. Solver Mechanics, `rustc 1.99.1` & `-Znext-solver`

The repository pins **`rustc 1.99.1`** (edition 2024) via `rust-toolchain.toml`, and the entire kernel + macro ABI is verified under **both** the default stable solver and `RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Znext-solver"`, at default `recursion_limit = 128`:

1. **`ParamEnv` elaboration**: `X: Dom::Expr<...>` elaborates to `Term + HasEval<__NF: Value<...>>`; `X: Dom::Value<...>` elaborates to `Elim + HasEval<__NF = Self> + Gate`; `L: IsDefEq<R>` elaborates to `HasEval<__NF = Eval<R>>`; GADT ATB equalities (`V: TVec::Value<T, N := E>`) enter `ParamEnv` through `flip_value_eq` for normalization.
2. **Rigid dispatch keeps inference bounded**: `Dtt::Evaluator`-headed `__CanCall` impls, rigid `Self` inside traits (`LocAll`), and rigid generic scrutinees (`DirectElim`) keep `ParamEnv` matching linear; nominal carriers (`Arm{Ctor}`, `Block`, `Match`, `Carrier`, `Fn<...>`) prevent `E0284` / `E0271` shadowing.
3. **Preempting `E0275` recursive overflow**: direct `let`-bound checking on `_Let_d` / `Block__CanCall` associated types and omitting evaluation on `=> !` arms prevent recursive `__CanCall` unfolding from masking real type errors (`bad_let_bound_recursive_preemption.rs` asserts `EXPECT_ABSENT: E0275` and expects the pretty `Mode::Value` diff instead).
4. **Definition-time totality**: `Dtt::BelowLookup` rejects non-structural recursive calls with `E0277` *at definition time* (`mltt_below_nonterm_grow.rs`, `mltt_below_nonterm_same_size.rs`, `mltt_below_unjustified_descent.rs`); mutual `__CanCall` supertrait cycles (`Ping <-> Pong`) never trigger rustc's fatal `E0391` before the driver's SCT pass runs, because `compat::explicit_supertrait_def_ids` reads HIR `GenericBound::Trait` paths directly.
5. **Dual-solver verification**: the entire workspace (including all **76** failing UI fixtures and all 4 showcases) is tested continuously under **both** the default stable solver and `-Znext-solver`.