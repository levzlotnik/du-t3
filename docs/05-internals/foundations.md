# Kernel & Trait-Solver Foundations

The core architectural bet of **`du-t3`** is simple: **do not write a type checker — make `rustc`'s own trait solver the sole soundness kernel.** Every dependent-type judgement in this chapter bottoms out in a plain Rust trait that `rustc` proves, normalizes, and rejects directly.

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

Why are they shaped this way?

1. **Separating `Expr` from `HasEval`** means classifying syntax (`<T as Expr>::__DttExprKind`) never triggers evaluation (`<T as HasEval>::__NF`). That lets `cargo-du-t3` discover and classify every domain, constructor, application, match, block, struct literal, attachment, and `?name` hole in **one pass** over `tcx.all_impls(Expr)` — even when a crate contains unfinished holes or ill-typed evaluation obligations.
2. **Leaving `__NF` unbounded** allows `zfn`s and `decl zfn`s to return ordinary Rust types (`u32`, `&'a str`, `Option<T>`) alongside DTT terms without fake wrappers or cyclic solver recursion.
3. **Arity-1 `IsDefEq<Rhs>`** elaborates `HasEval<__NF = Eval<Rhs>>` directly as a supertrait, handing `rustc`'s solver normalized equality in any `where` clause; the blanket `impl` discharges it whenever both sides agree.
4. **Blanket `Normalizes`** means any expression that infers a type and evaluates idempotently (`Eval<Eval<X>> == Eval<X>`) to a typed normal form *automatically* satisfies `Normalizes` — no per-domain bookkeeping and no nested `<Self as InferType>::Type` projection cycle under the trait solver.
5. **`OfType<T>` enforces subject reduction** with one uniform surface bound: users write only `X: OfType<T>`; the blanket `impl` checks that both the syntactic type and the normal form's type are definitionally equal to `T`.
6. **Built-in diagnostics**: every judgement carries `#[diagnostic::on_unimplemented]` with a surface-framed message, label, and a note pointing unfinished `?name` holes at `cargo du-t3 list-holes` / `cargo du-t3 fill-holes` — pure `rustc`, no driver required.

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

Every computation judgement (`Fn__CanCall`, `Arm*__CanCall`, `Block__CanCall`, `_Let_d`, `Match__CanCall`, `App__CanCall`, `__ApplyWhere` carriers, no-op `Ctor__CanCall` markers) is a subtrait of `Dtt::CanCompute`, and **only `Dtt::Evaluator` implements `Dtt::CanCompute`**. Evaluation therefore never escapes the kernel: a user crate cannot forge an evaluator, and `cargo-du-t3` can identify every computation trait by one `DefId`.

---

## 3. The `Dom::{Term, Expr, Value}` NbE System

Inside `du_t3::program!`, users write **only `Dom::Value`** (alongside `OfType<T>`, `Type`, `:=`, and `Eval<L> = R`). Behind the scenes, the macro translates every item, bound, `where` clause, and projection across three judgements representing the three phases of Normalization by Evaluation (NbE):

- **`Dom::Term`** — lazy syntactic formation with zero evaluation (`InferType`).
- **`Dom::Expr`** — normalizable expressions (`Dtt::Expr + Term + HasEval<__NF: Value>`).
- **`Dom::Value`** — sealed evaluated normal forms (`Dtt::Value + Elim + HasEval<__NF = Self> + Gate`). Used on constructors, matchers, `__CanCall` parameters, positional domain parameters, and runtime structs so normal forms are always canonical and monomorphization-safe.

Every domain mints those three blanket judgements:

```rust,ignore
pub trait Term: Dtt::Term + Intro + InferType<Type: IsDefEq<AsType>> {}
pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}
pub trait Value: Dtt::Value + Elim + HasEval<__NF = Self> + formation::Gate {}
```

### Directional Index Normalization

For indexed domains (like `LenVec<T, N>`), we must relate the *surface* index expression `E` to the *evaluated* index `Eval<Self>::N` without placing two `HasEval::__NF` bounds on the same type (which triggers `E0284` in `rustc`). The solution is directional:

```rust,ignore
// On `Dom::Term`: syntactic index equality, no evaluation of `Self`.
N: IsDefEq<<Eval<Self> as Intro<...>>::N>

// Surface bound `V: Dom::Value<T, N := E>` translates to:
//   in `Expr` positions:  V: Dom::Expr<T, __NF: Dom::Value<T, N: IsDefEq<E>>>
//   in `Value` positions: V: Dom::Value<T, N: IsDefEq<E>>
```

Because `IsDefEq` normalizes `Eval<L> ↦ Eval<R>`, the chain `Eval<V::N> ↦ Eval<Eval<V>::N> ↦ Eval<E>` resolves with exactly one `HasEval::__NF` bound on each type — zero `E0284` on both the default and next-generation solvers.

### How Surface Bounds Translate (`analyze/bounds.rs`)

| Surface bound | `Weak` (`Term`) | `RawValue` (`Expr`) | `Canonical` (`Value`, ctor / arm / `__CanCall`) |
|---|---|---|---|
| `Dom::Value<P...>` | `Dom::Term<P...>` | `Dom::Expr<P...>` | `Dom::Value<P...>` |
| `Dom::Value<P, I = E>` | `Dom::Term<P, I: IsDefEq<E>>` | `Dom::Expr<P, __NF: Dom::Value<P, I: IsDefEq<E>>>` | `Dom::Value<P, I: IsDefEq<E>>` |
| `OfType<T>` | `InferType<Type: IsDefEq<T>>` | `OfType<T>` | `OfType<T> + HasEval<__NF = Field>` |
| `Type` / plain Rust | verbatim (strips Rust conjuncts paired with `OfType<...::AsType>`) | verbatim | verbatim (strips Rust conjuncts + sibling `IsDefEq`) |

A fourth mode, `Verbatim`, preserves the written judgement (`Value` / `Expr` / `Term`) as-is.

Three invariants keep the colors sound:

- **Color-crossing on `InferType`**: parameters used only in the value body weaken to `Term`, while parameters appearing inside a *type* (return `AsType<..., P>`, sibling `IsDefEq<...P...>`, or `where IsDefEq`) stay `Value`.
- **Return checking must actually evaluate**: `_ReturnCheck` never assumes `#expr: OfType<T>` as a precondition; instead, `type _Ret: OfType<T>` and `Arm*__CanCall::__Dtt_Arm_Out` force `rustc` to prove the declared domain and index bounds at definition time.
- **One `__NF` bound per type**: index equalities in `Expr` positions always go through `__NF: Value<..., Idx: IsDefEq<E>>` so `rustc` never hits `E0284`.

---

## 4. How `zfn`s Evaluate (`Dtt::Evaluator` and `Fn__CanCall`)

When you write a `zfn`, `du-t3-macros` splits evaluation into two clean pieces:

1. **A `Value`-headed call trait (`Fn__CanCall`)** inside the hidden module `__du_t3_compute_<Fn>`. It inherits `Dtt::CanCompute` (so only `Dtt::Evaluator` can implement it), takes *already-evaluated* `Dom::Value` arguments, and exposes `type __Dtt_Out` bounded by the declared return type. Every helper call inside a body or arm adds the callee's `__CanCall` bound onto `Self` (using `Callee__LocalEval<Self, ...>` as the RHS projection). Because `Self` is a rigid generic parameter inside traits, `rustc` resolves every callee from `ParamEnv` without falling back to global impls or blowing up recursion depth.
2. **A single `Expr → Value` bridge (`impl HasEval for Fn<...>`)** that evaluates each `Expr` argument via `Eval<Arg>` and delegates to `Dtt::Evaluator: Fn__CanCall<Eval<Args>...>`.

For a top-level `match` function like `TNat::Add`, the `impl __CanCall for Dtt::Evaluator` dispatches straight to `<__Self as TNat::Elim>::Rec<_match_0::Matcher<M>>`. Because `__Self` is a rigid generic parameter, the eliminator stays rigid in `ParamEnv` and compiles cleanly under default `recursion_limit = 128` on both solvers. Each match arm gets its own `Arm<Ctor>__CanCall` trait that bundles the arm body's callee bounds into supertraits (and includes `IH_*` hypotheses when an arm contains a `?name` hole).

<div class="dtt-flow" data-preset="lowering" data-legend="1:Value-headed __CanCall|2:Rigid Eliminator dispatch|3:Expr → Value bridge|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    /*[1*/zfn Add<__Self: TNat::Value, M: TNat::Value>: TNat::Value/*]*/ {
        /*[2*/match __Self {
            TNat::Zero => M,
            TNat::Succ<P: TNat::Value> =>
                TNat::Succ<Add<P, M>>,
        }/*]*/
    }
}

// Callers can pass unevaluated expressions (`Expr`):
/*[3*/type Five = Add<Add<TNat::lit!(1), TNat::lit!(2)>, TNat::lit!(2)>;/*]*/
```

```rust,pane-lowered
pub struct Add<__Self, M>(...);
pub use __du_t3_compute_Add::{
    AsTerm as Add__Lambda,
    __CanCall as Add__CanCall,
    __LocalEval as Add__LocalEval,
};

pub mod __du_t3_compute_Add {
    impl<__Self: TNat::Term, M: TNat::Term> InferType for Add<__Self, M> {
        type Type = TNat::AsType;
    }

    /*[1*/pub trait __CanCall<__Self: TNat::Value, M: TNat::Value>
        : Dtt::CanCompute
    {
        type __Dtt_Out: TNat::Value;
    }
    pub type __LocalEval<__E: __CanCall<__Self, M>, __Self: TNat::Value, M: TNat::Value>
        = <__E as __CanCall<__Self, M>>::__Dtt_Out;/*]*/

    /*[2*/impl<__Self: TNat::Value, M: TNat::Value> __CanCall<__Self, M>
        for Dtt::Evaluator
    where
        <__Self as TNat::Elim>::Rec<_match_0::Matcher<M>>: HasEval<__NF: TNat::Value>,
    {
        type __Dtt_Out = Eval<<__Self as TNat::Elim>::Rec<_match_0::Matcher<M>>>;
    }/*]*/

    /*[3*/impl<__Self: TNat::Expr, M: TNat::Expr> HasEval for Add<__Self, M>
    where
        Dtt::Evaluator: __CanCall<Eval<__Self>, Eval<M>>,
    {
        type __NF = <Dtt::Evaluator as __CanCall<Eval<__Self>, Eval<M>>>::__Dtt_Out;
    }/*]*/
}
```

```text,pane-ir
/*[4*/ZfnId(Add)  [ExprKind::ZfnApp]
  params: (__Self: TNat, M: TNat) -> TNat
  can_call: Add::__CanCall
  eval_bridge: impl HasEval for Add<__Self, M>
  └─ MatchId(_match_0)  [scrut = __Self : TNat]
       ├─ Arm(Zero)    -> M
       └─ Arm(Succ(P)) -> TNat::Succ<Add<P, M>>/*]*/
```

</div>

External items are brought into scope with **kind-tagged `use`** (`use TNat::Add is zfn;`, `use TNat::Zero is ctor;`, `use TFn is decl zfn;`, `use TNat is zenum;`, `use Config is zstruct;`) or declared already-in-scope via **`extern`** (`extern TNat::Add is zfn;`). Constructors keep unconditional deep-NbE `impl HasEval` plus no-op `Ctor__CanCall: Dtt::CanCompute` markers, because wrapping an external constructor in `<Self as Ctor__CanCall>::__Dtt_Out` would leave an unnormalized projection in `ParamEnv` that fails matching (`E0271`/`E0277`).

---

## 5. How Every Construct Lowers to Rust Modules

The **"U"** in **`du-t3`** (**Dependent *Uniform* Type Theory in Traits**) means Rust's module system itself handles sealing, lexical scoping, computation, and cross-crate reflection. Each surface construct lowers into a predictable module layout pinned in `du-t3-macros/src/convention.rs`. Hover or click any region in the panes below to trace the lowering (boilerplate `PhantomData` fields are elided with `...`).

### 5.1 Plain Inductive Types (`zenum`)

A plain `zenum` mints `pub mod Dom` with four uniform positions — `formation`, `intro`, `elim`, and `conv` — plus blanket `Term`, `Expr`, and `Value` judgements. Each constructor gets a struct, a no-op `Ctor__CanCall` marker, and a `Ctor__Lambda` token.

<div class="dtt-flow" data-preset="lowering" data-legend="1:Domain & seal|2:Constructors|3:Eliminator|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    /*[1*/zenum TBool/*]*/ {
        /*[2*/False,
        True,/*]*/
    }
}
```

```rust,pane-lowered
/*[1*/pub mod TBool {
    pub mod formation {
        pub(super) mod seal { pub trait Sealed {} }
        pub trait Gate: seal::Sealed {}
        impl<__T: seal::Sealed> Gate for __T {}
        pub struct AsType;
        impl Dtt::Expr for AsType { type __DttExprKind = Dtt::ExprKind::Zenum; }
        impl Type for AsType {}
    }
    pub use formation::AsType;
/*]*/
    /*[2*/pub mod intro {
        pub struct False;
        pub struct True;
        impl seal::Sealed for False {}
        impl seal::Sealed for True {}
        impl InferType for False { type Type = AsType; }
        impl HasEval for False { type __NF = False; }
        pub trait False__CanCall: Dtt::CanCompute {}
        impl False__CanCall for Dtt::Evaluator {}
    }
    pub use intro::{False, True, False__CanCall, True__CanCall};
    pub struct False__Lambda;
    pub struct True__Lambda;/*]*/

    /*[3*/pub mod elim { pub mod small { /* Motive, Matcher, Elim */ } pub mod large { ... } }
    pub mod conv { /* impl Elim for False / True */ }
    pub trait Term: Dtt::Term + Intro + InferType<Type: IsDefEq<AsType>> {}
    pub trait Expr: Dtt::Expr + Term + HasEval<__NF: Value> {}
    pub trait Value: Dtt::Value + Elim + HasEval<__NF = Self> + Gate {}
}/*]*/
```

```text,pane-ir
/*[4*/ZenumId(TBool)  [ExprKind::Zenum]
  ctors: [False, True]
  params: []
  indices: []
  gate: TBool::formation::Gate
  elim: small::Elim + large::Elim/*]*/
```

</div>

### 5.2 Indexed GADTs (`zenum` with indices)

Adding `: <N: TNat::Value> -> Type` adds an associated type `type N: TNat::Expr;` to `intro::Intro`. Each constructor pins its concrete index (`type N = TNat::Zero;` or `TNat::Succ<K>`), and `VCons`'s `HasEval` enforces the index bound on `Tail` via `Expr<..., __NF: Value<..., N: IsDefEq<K>>>`.

<div class="dtt-flow" data-preset="lowering" data-legend="1:Indexed family|2:VNil index = 0|3:VCons index = Succ<K>|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    /*[1*/zenum LenVec<T: Type>: <N: TNat::Value> -> Type/*]*/ {
        /*[2*/VNil<T> => LenVec::Value<T, N = TNat::Zero>,/*]*/
        /*[3*/VCons<T, K: TNat::Value, Head: OfType<T>,
              Tail: LenVec::Value<T, N = K>>
            => LenVec::Value<T, N = TNat::Succ<K>>,/*]*/
    }
}
```

```rust,pane-lowered
pub mod LenVec {
    /*[1*/pub mod formation {
        pub struct AsType<T, N>(...);
        impl<T: Type, N: HasEval> Type for AsType<T, N> {}
    }
    pub mod intro {
        pub trait Intro<T: Type>: Dtt::Intro + InferType<Type = AsType<T, Self::N>> {
            type N: TNat::Expr;
        }/*]*/
        /*[2*/pub struct VNil<T>(...);
        impl<T: Type> Intro<T> for VNil<T> {
            type N = TNat::Zero;
        }/*]*/
        /*[3*/pub struct VCons<T, K, Head, Tail>(...);
        impl<T: Type, K: TNat::Expr, Head: InferType<Type: IsDefEq<T>>,
             Tail: super::Term<T, N: IsDefEq<K>>> Intro<T> for VCons<T, K, Head, Tail>
        {
            type N = TNat::Succ<K>;
        }/*]*/
    }
}
```

```text,pane-ir
/*[4*/ZenumId(LenVec)  [ExprKind::Zenum]
  params: [T: Type]
  indices: [N: TNat::Value]
  ctors:
    ├─ VNil<T> -> N = TNat::Zero
    └─ VCons<T, K, Head, Tail: LenVec<T, K>> -> N = TNat::Succ<K>/*]*/
```

</div>

### 5.3 Dependent Records & Runtime Carriers (`zstruct`)

A `zstruct` emits a weakened `intro::Interface` (so inline struct literals need no `where` clauses), an unbounded runtime newtype `Data<..., I>(pub I)` carrying `new`, `into_inner`, accessors, `Deref`, and `DerefMut`, and an auto-generated object-safe `AsDynTrait` implemented for every `Value` point.

<div class="dtt-flow" data-preset="lowering" data-legend="1:zstruct Interface|2:Data<..., I> carrier|3:AsDynTrait|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    /*[1*/zstruct Config<N: TNat::Value> {
        type Tag: TNat::Value;
        /*[3*/fn label(&self) -> &'static str;/*]*/
    }/*]*/
}
```

```rust,pane-lowered
pub mod Config {
    /*[1*/pub mod intro {
        pub trait Interface<N: TNat::Value>: Dtt::Interface {
            type Tag: TNat::Term;
            fn label(&self) -> &'static str;
        }
    }/*]*/
    /*[2*/pub struct Data<N, I>(pub I, ...);
    impl<N: TNat::Value, I: Interface<N>> Data<N, I> {
        pub fn new(inner: I) -> Self { ... }
        pub fn into_inner(self) -> I { ... }
    }
    impl<N: TNat::Value, I: Interface<N<...>, Tag: TNat::Expr>>
        seal::Sealed for Data<N, I> {}/*]*/
    /*[3*/pub trait AsDynTrait<N: TNat::Value> {
        fn label(&self) -> &'static str;
    }
    impl<N: TNat::Value, I: Interface<N>> AsDynTrait<N> for Data<N, I> {
        fn label(&self) -> &'static str { self.0.label() }
    }/*]*/
}
```

```text,pane-ir
/*[4*/ZstructId(Config)  [ExprKind::Zstruct]
  params: [N: TNat::Value]
  items:
    ├─ type Tag: TNat::Value  (proj: Config::Tag)
    └─ fn label(&self) -> &'static str  (in AsDynTrait)
  carrier: Config::Data<N, I>/*]*/
```

</div>

### 5.4 `zfn` with Compute Blocks (`{ let ... }`)

Sequential `let` bindings lower into a `_block_k` module. Independent `let`s are grouped into **topological-frontier layers** (`_Let_0`, `_Let_1`, …) inheriting `Dtt::ComputeBlockLayer` so diamond DAGs share work in `O(N)` instead of blowing up `2^N`. (Section 8 details the frontier algorithm.)

<div class="dtt-flow" data-preset="lowering" data-legend="1:Block module|2:Frontier _Let_0 (parallel)|3:Frontier _Let_1 (depends on _Let_0)|4:Block__CanCall tail">

```rust,pane-surface
du_t3::program! {
    extern TNat::{Add, Mul} is zfn;

    zfn Diamond<A: TNat::Value, B: TNat::Value>: TNat::Value {
        /*[1*/{
            /*[2*/let L: TNat::Value = TNat::Add<A, B>;
            let R: TNat::Value = TNat::Mul<A, B>;/*]*/
            /*[3*/let S: TNat::Value = TNat::Add<L, R>;/*]*/
            /*[4*/TNat::Mul<S, S>/*]*/
        }/*]*/
    }
}
```

```rust,pane-lowered
/*[1*/pub mod _block_0 {
    pub struct Block<A, B>(...);/*]*/
    /*[2*/pub trait _Let_0<A: TNat::Value, B: TNat::Value>
        : Dtt::ComputeBlockLayer
        + TNat::Add__CanCall<A, B>
        + TNat::Mul__CanCall<A, B>
    {
        type L: TNat::Value;
        type R: TNat::Value;
    }
    impl<A: TNat::Value, B: TNat::Value> _Let_0<A, B> for Dtt::Evaluator {
        type L = <Self as TNat::Add__CanCall<A, B>>::__Dtt_Out;
        type R = <Self as TNat::Mul__CanCall<A, B>>::__Dtt_Out;
    }/*]*/
    /*[3*/pub trait _Let_1<A: TNat::Value, B: TNat::Value>
        : Dtt::ComputeBlockLayer
        + _Let_0<A, B>
        + TNat::Add__CanCall<<Self as _Let_0<A, B>>::L, <Self as _Let_0<A, B>>::R>
    {
        type S: TNat::Value;
    }
    impl<A: TNat::Value, B: TNat::Value> _Let_1<A, B> for Dtt::Evaluator {
        type S = <Self as TNat::Add__CanCall<
            <Self as _Let_0<A, B>>::L,
            <Self as _Let_0<A, B>>::R,
        >>::__Dtt_Out;
    }/*]*/
    /*[4*/pub trait Block__CanCall<A: TNat::Value, B: TNat::Value>
        : _Let_1<A, B>
        + Dtt::ComputeBlock
        + TNat::Mul__CanCall<<Self as _Let_1<A, B>>::S, <Self as _Let_1<A, B>>::S>
    {
        type __Dtt_Block_Out: TNat::Value;
    }
    impl<A: TNat::Value, B: TNat::Value> Block__CanCall<A, B> for Dtt::Evaluator {
        type __Dtt_Block_Out = <Self as TNat::Mul__CanCall<
            <Self as _Let_1<A, B>>::S,
            <Self as _Let_1<A, B>>::S,
        >>::__Dtt_Out;
    }/*]*/
}
```

```text,pane-ir
/*[1*/BlockId(_block_0)  [ExprKind::ComputeBlock]
  layers:
    ├─ /*[2*/_Let_0: [L = Add<A, B>, R = Mul<A, B>]/*]*/
    └─ /*[3*/_Let_1: [S = Add<L, R>]/*]*/
  tail: /*[4*/Mul<S, S>/*]*//*]*/
```

</div>

### 5.5 Recursive Module Nesting Inside `zfn`

`zfn` emission never flattens nested expressions into one module. It nests Rust `pub mod`s 1-to-1 with the lexical tree of the `zfn` body, forwarding scope depth-invariantly via `use super::__fn::*; use super::__scope; use super::__fn;`. Step through the guided walkthrough below:

<div class="dtt-flow" data-preset="lowering"
  data-legend="1:zfn root|2:Outer match (_match_0)|3:Inline zstruct (_struct_0)|4:Compute block (_block_0)|5:Inner match (_match_1)"
  data-steps="1:Step lowers to a struct plus a hidden __du_t3_compute_Step module holding __CanCall and scope aliases.|2:Matching N generates _match_0 with its Matcher and one Arm struct per constructor.|3:The inline Config::Value { ... } literal hoists into _struct_0::Carrier implementing Config::Interface.|4:The block inside Succ creates _block_0 with a _Let_0 frontier trait for Twice.|5:The inner match on M nests _match_1 directly inside _block_0 so Twice is already in scope.">

```rust,pane-surface
du_t3::program! {
    extern TNat::Add is zfn;

    /*[1*/zfn Step<N: TNat::Value, M: TNat::Value>: Config::Value/*]*/ {
        /*[2*/match N {
            TNat::Zero => /*[3*/Config::Value {
                type Tag = M;
            }/*]*/,
            TNat::Succ<P: TNat::Value> => /*[4*/{
                let Twice: TNat::Value = TNat::Add<P, P>;
                /*[5*/match M {
                    TNat::Zero => Config::Value { type Tag = Twice; },
                    TNat::Succ<Q: TNat::Value> => Step<P, Q>,
                }/*]*/
            }/*]*/,
        }/*]*/
    }
}
```

```rust,pane-lowered
/*[1*/pub struct Step<N, M>(...);
pub mod __du_t3_compute_Step {
    pub use super as __scope;
    pub use self as __fn;
    pub trait __CanCall<N: TNat::Value, M: TNat::Value>: Dtt::CanCompute {
        type __Dtt_Out: Config::Value;
    }
    impl<N: TNat::Value, M: TNat::Value> __CanCall<N, M> for Dtt::Evaluator {
        type __Dtt_Out = <Self as _match_0::Match__CanCall<N, M>>::__Dtt_Out;
    }
/*]*/
    /*[2*/pub mod _match_0 {
        use super::__fn::*;
        pub struct Matcher<M>(...);
        pub struct ArmZero<M>(...);
        pub struct ArmSucc<M, P, IH>(...);

        /*[3*/pub mod _struct_0 {
            pub struct Carrier<M>(...);
            impl<M: TNat::Value> Config::Interface for Carrier<M> {
                type Tag = M;
            }
        }/*]*/

        /*[4*/pub mod _block_0 {
            pub struct Block<M, P, IH>(...);
            pub trait _Let_0<M, P, IH>: Dtt::ComputeBlockLayer {
                type Twice: TNat::Value;
            }
            impl<M, P, IH> _Let_0<M, P, IH> for Dtt::Evaluator { ... }
            pub trait Block__CanCall<M, P, IH>: Dtt::CanCompute { ... }
            impl<M, P, IH> Block__CanCall<M, P, IH> for Dtt::Evaluator { ... }

            /*[5*/pub mod _match_1 {
                use super::__fn::*;
                pub struct Match<M, P, IH, Twice>(...);
                pub struct Matcher<P, IH, Twice>(...);
                pub struct ArmZero<P, IH, Twice>(...);
                pub struct ArmSucc<P, IH, Twice, Q>(...);
            }/*]*/
        }/*]*/
    }/*]*/
}
```

```text,pane-ir
/*[1*/ZfnId(Step)  [ExprKind::ZfnApp]
  params: (N: TNat, M: TNat) -> Config
  can_call: Step::__CanCall/*]*/
  └─ /*[2*/MatchId(_match_0)  [scrut = N : TNat]
       ├─ Arm(Zero)
       │    └─ /*[3*/StructLitId(_struct_0)  [ExprKind::StructCarrier]
       │         domain: Config, fields: [Tag = M]/*]*/
       └─ Arm(Succ(P), ih: [IH])
            └─ /*[4*/BlockId(_block_0)  [ExprKind::ComputeBlock]
                 layers: [_Let_0: Twice = TNat::Add<P, P>]
                 tail:
                   └─ /*[5*/MatchId(_match_1)  [scrut = M : TNat]
                        ├─ Arm(Zero) -> StructLit(Config { Tag = Twice })
                        └─ Arm(Succ(Q)) -> RecCall(Step<P, Q>)/*]*//*]*//*]*/
```

</div>

### 5.6 First-Class Pi Signatures (`decl zfn` + `impl zfn`)

A `decl zfn` emits a sealed `Lambda<TArgs..., I>` handle and an `intro::Interface<TArgs...>` with an `Apply` GAT. Blankets `__Arg_k: Dtt::PiArg` and sealed `__ApplyWhere: Dtt::PiApplyWhere` carry the argument and precondition bounds so `impl zfn` works across crates with zero repeated bounds.

<div class="dtt-flow" data-preset="lowering" data-legend="1:Pi signature|2:Lambda & Interface|3:Attachment|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    /*[1*/decl zfn NatOp {} <N: TNat::Value> -> TNat::Value;/*]*/

    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    /*[3*/impl zfn NatOp {} for Double<N>;/*]*/
}
```

```rust,pane-lowered
/*[1*/pub mod NatOp {
    pub mod intro {
        pub trait __Arg_0: Dtt::PiArg + TNat::Value {}
        pub trait Interface: Dtt::PiInterface + Dtt::Expr {
            type Apply<N: __Arg_0>: TNat::Term;
        }
        /*[2*/pub struct Lambda<I>(...); // sealed, ExprKind::PiLambda/*]*/
    }
    pub trait Value: Dtt::Value + Intro + HasEval<__NF = Self> + Gate {
        type __PiInterface: Interface;
    }
    pub struct App<F, N>(...);
    pub trait App__CanCall<F: Value, N: TNat::Value>: Dtt::CanCompute {
        type __Dtt_Out: TNat::Value;
    }
    impl<F: Value, N: TNat::Value> App__CanCall<F, N> for Dtt::Evaluator
    where
        F::__PiInterface: Interface,
    {
        type __Dtt_Out = Eval<<F::__PiInterface as Interface>::Apply<N>>;
    }
}/*]*/

/*[3*/impl NatOp::Interface for Double__Lambda {
    type Apply<N: NatOp::intro::__Arg_0> = Double<N>;
}/*]*/
```

```text,pane-ir
/*[4*/DeclZfnId(NatOp)  [ExprKind::Pi]
  type_args: []
  applied: [N: TNat::Value] -> TNat::Value
  attachments:
    └─ AttachmentId(Double__Lambda -> NatOp)/*]*/
```

</div>

### 5.7 Named Typed Holes (`?name`)

Named typed holes stay flat per function under `<Fn>::holes::<name>` so `?name` paths are unique within `Fn`, while their `Dtt::ExprKind::Hole<super::super::AsTerm, Enclosing>` tag points directly at the exact nested carrier (`MatchArm`, `Matcher`, `PiMotiveStep`, `BRecStepImpl`, `Block`, `Match`, `ZfnApp`, or `StructCarrier`). Because `Hole` omits `impl HasEval`, plain `rustc` rejects it cleanly with `E0277`, while `cargo-du-t3` reads the `Enclosing` tag in `O(1)` to infer the goal.

<div class="dtt-flow" data-preset="lowering" data-legend="1:?base hole|2:Flat holes module|3:Enclosing carrier tag|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => /*[1*/?base/*]*/,
            TNat::Succ<P: TNat::Value> => Step<P, B>,
        }
    }
}
```

```rust,pane-lowered
pub mod __du_t3_compute_Step {
    /*[2*/pub mod holes {
        pub mod base {
            pub struct Hole<B>(...);
            impl<B> Dtt::Expr for Hole<B> {
                type __DttExprKind = Dtt::ExprKind::Hole<
                    super::super::AsTerm,
                    /*[3*/_match_0::ArmZero<B>/*]*/,
                >;
            }
            // No `impl HasEval` -> plain rustc rejects with E0277.
        }
    }/*]*/
}
```

```text,pane-ir
/*[4*/HoleId(Step::base)  [ExprKind::Hole]
  owner: ZfnId(Step)
  enclosing: MatchArm(_match_0::ArmZero)
  captures: [B: TNat::Value]
  site: match_arm/*]*/
```

</div>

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

### Cross-Crate Sealing, Kernel Domains & Compile-Time Negative Tests

- **Sealing**: `formation::seal` is `pub(super)` — visible inside `pub mod Dom`, completely private everywhere else. Forging `impl Dom::formation::Gate for Rogue {}` fails with **`E0277`** (`Rogue: seal::Sealed` unsatisfied); attempting to name `Dom::formation::seal::Sealed` fails with **`E0603`** (private module).
- **Kernel domains**: `Unit` (`crates/du-t3-core/src/unit.rs`, full expanded `zenum Unit { Tt }` MLTT ABI with `elim::{small, large}`) and `Void` (`crates/du-t3-core/src/void.rs`, empty `zenum Void {}` + `pub type Absurd<T: Type, V: Expr> = <Eval<V> as elim::small::Elim>::Rec<AbsurdMatcher<T>>`, proving *ex falso quodlibet* — `Absurd<T, V>: OfType<T>` — with zero `unsafe`).
- **Compile-time negative tests (`crates/du-t3-core/src/teeth.rs`)**: `#[cfg(test)]` assertions pinning the seven judgements, the `Unit`/`Void` domain contracts, the 30-constructor `Dtt::ExprKind` with all four sealed predicates, and zero-collision projection of `Out`/`Kind` associated types; plus corpus UI fixtures (`nonvacuity_wrong_assert_eq.rs`, `rogue_gate_cross_crate.rs`, `seal_path_private.rs`, `pi_rogue_canonical_gate.rs`) guard against accidentally vacuous trait bounds.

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
| 18 | `MatchAsType` | `_match_k::MatchAsType` motive type formers | — |
| 19 | `TypeSort` | `__du_t3_compute_<Fn>::TypeSort` type-returning sorts | — |
| 20 | `IndexPlaceholder` | Erased index argument slots on `AsType` inside `ZenumCtor` | — |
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

## 7. Recursion & Termination

`du-t3` classifies every top-level parameter-`match` `zfn` into one of four recursion strategies (`analyze/recursion.rs`). Whenever possible, it rewrites recursive calls straight into the domain's Lean-style eliminator so `rustc` itself proves termination.

### 7.1 Single-Step Structural Recursion (`Elim::Rec`)

When recursive calls step down by exactly one constructor and keep extra arguments unchanged (like `Add`), `du-t3` emits a standard `<Scrut as Dom::Elim>::Rec<Matcher>` eliminator. Under large elimination, the arm reads the inductive hypothesis `IH_P::__DttUnwrap` directly (zero self-calls); under small elimination, `ArmSucc__CanCall` keeps `Add__CanCall<P, M>` so symbolic index reduction (`Add<Succ<K>, M> ↦ Succ<Add<K, M>>`) works cleanly for generic `K`.

<div class="dtt-flow" data-preset="lowering" data-legend="1:1-step call|2:Elim::Rec dispatch|3:Matcher arm with IH_P|4:Strategy">

```rust,pane-surface
du_t3::program! {
    zfn Add<A: TNat::Value, M: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => M,
            TNat::Succ<P: TNat::Value> => TNat::Succ</*[1*/Add<P, M>/*]*/>,
        }
    }
}
```

```rust,pane-lowered
/*[2*/impl<A: TNat::Value, M: TNat::Value> __CanCall<A, M> for Dtt::Evaluator
where
    <A as TNat::Elim>::Rec<_match_0::Matcher<M>>: HasEval<__NF: TNat::Value>,
{ ... }/*]*/

/*[3*/impl<M: TNat::Value> TNat::Matcher for _match_0::Matcher<M> {
    type Zero = ArmZero<M>;
    type Succ<P: TNat::Value, IH_P> = ArmSucc<M, P, IH_P>;
}/*]*/
```

```text,pane-ir
/*[4*/RecStrategy::PureIh
  scrut: A : TNat
  descent: 1 step (Succ<P> -> P)
  extra_args: fixed ([M])/*]*/
```

</div>

### 7.2 Pi-Motive Recursion (Changing Extra Parameters)

When a 1-step recursive call *changes* extra parameters (for example `Sub<P, Q>` decreasing `M` too, or `TVec::Zip`), a constant motive cannot carry the inductive hypothesis. `du-t3` synthesizes a local `pub mod _pi_motive` signature (a full `decl zfn`) so `IH_P` itself is a Pi function. Every self-call rewrites to `_pi_motive::App<..., IH_P, NewArgs...>` — **zero self-calls** by construction.

<div class="dtt-flow" data-preset="lowering" data-legend="1:Changing extra arg Q|2:Synthesized _pi_motive|3:Rewritten to App|4:Strategy">

```rust,pane-surface
du_t3::program! {
    zfn Sub<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => TNat::Zero,
            TNat::Succ<P: TNat::Value> => match B {
                TNat::Zero => A,
                TNat::Succ<Q: TNat::Value> => /*[1*/Sub<P, Q>/*]*/,
            },
        }
    }
}
```

```rust,pane-lowered
/*[2*/pub mod _pi_motive {
    // Full `decl zfn` ABI representing `fn(B: TNat::Value) -> TNat::Value`
    pub trait Interface: Dtt::PiInterface + Dtt::Expr { ... }
    pub struct App<F, B>(...);
}/*]*/

/*[3*/pub mod _match_0 {
    pub struct Step_Succ<P, IH_P>(...); // ExprKind::PiMotiveStep
    // Recursive call `Sub<P, Q>` rewrites to:
    //   _pi_motive::App<IH_P, Q>
    pub struct Lam_Succ<P, IH_P>(...);  // ExprKind::PiMotiveLam
}/*]*/
```

```text,pane-ir
/*[4*/RecStrategy::PiMotive
  scrut: A : TNat
  descent: 1 step (Succ<P> -> P)
  extra_args: changing ([B -> Q])
  self_calls: 0 (rewritten to _pi_motive::App)/*]*/
```

</div>

### 7.3 Multi-Step / Course-of-Values Recursion (`below::BRecOn`)

When a function recurses two or more constructors deep (like `Fib`), or passes a non-structural argument, `du-t3` lowers through the domain's `pub mod below` — a direct reproduction of Lean 4's `Nat.below` / `brecOn.go` / `brecOn` built on five purely-syntactic kernel primitives (`Dtt::{BelowPairType, BelowPair, BelowPairProj, BelowEntry, BelowLookup}`):

- `BelowPairType<A, B>` / `BelowPair<Fst, Snd>` build the course-of-values product lazily (`HasEval` evaluates only `Fst`, leaving unused thunks untouched).
- `BelowPairProj` projects `.1` / `.2` to fetch cached answers for strict sub-terms (`P`, `Q`, …).
- `BelowEntry<SubTerm, Ans>` tags each entry with the exact strict sub-term it answers.
- **`BelowLookup<Target>` is the compile-time trap**: it is implemented only when `Target` appears inside the `BelowPair` table. If a recursive call targets a non-smaller term (`Zero`, `Succ<K>`, or `Succ<Succ<K>>` inside a `Succ<K>` arm), `rustc` rejects the definition immediately with **`E0277`** (`not a structurally smaller sub-term`).

<div class="dtt-flow" data-preset="lowering" data-legend="1:2-step recursion|2:BRecMatcher & BRecStep|3:BelowPairProj / BelowLookup|4:Strategy">

```rust,pane-surface
du_t3::program! {
    extern TNat::Add is zfn;

    zfn Fib<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<P: TNat::Value> => match P {
                TNat::Zero => TNat::lit!(1),
                TNat::Succ<Q: TNat::Value> =>
                    /*[1*/TNat::Add<Fib<P>, Fib<Q>>/*]*/,
            },
        }
    }
}
```

```rust,pane-lowered
/*[2*/impl __CanCall<N> for Dtt::Evaluator
where
    <N as TNat::Elim>::Rec<TNat::below::BRecMatcher<_match_0::StepImpl>>: HasEval<...>,
{ ... }/*]*/

/*[3*/pub mod _match_0 {
    pub struct StepImpl<...>(...); // ExprKind::BRecStepImpl
    // Fib<P> -> Dtt::BelowPairProj::Fst of __Below
    // Fib<Q> -> Dtt::BelowPairProj::Fst of __Below::Snd
    // Non-structural `Fib<Succ<P>>`:
    //   <__Below as Dtt::BelowLookup<Succ<P>>>::Ans  -> E0277!
}/*]*/
```

```text,pane-ir
/*[4*/RecStrategy::BelowBRec
  scrut: N : TNat
  descent: depth >= 2 (Succ<Succ<Q>>)
  table: TNat::below::BRecOn
  trap: Dtt::BelowLookup (E0277 on bad calls)/*]*/
```

</div>

### 7.4 Mutual Recursion & Size-Change Termination (SCT)

Single-function recursors cannot express mutual recursion (`Ping` calling `Pong` calling `Ping`). For mutual cycles — and any kept self-calls — `cargo-du-t3`'s Phase 2A pass (`checks/termination.rs`) runs **Lee–Jones–Ben-Amram Size-Change Termination (SCT)** over the unified call graph of `zfn`, `_match_k`, `_block_k`, and `_struct_k` modules.

<div class="dtt-flow" data-preset="lowering" data-legend="1:Mutual definitions|2:__CanCall supertrait cycle|3:SCT call graph">

```rust,pane-surface
du_t3::program! {
    /*[1*/zfn Ping<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<P: TNat::Value> => Pong<P>,
        }
    }
    zfn Pong<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<P: TNat::Value> => Ping<P>,
        }
    }/*]*/
}
```

```rust,pane-lowered
/*[2*/// HIR direct supertraits let SCT inspect this cycle
// without triggering rustc's fatal E0391 query loop.
pub trait ArmSucc__CanCall<P: TNat::Value>
    : Dtt::CanCompute + Pong__CanCall<P> { ... }
pub trait ArmSucc__CanCall<P: TNat::Value>
    : Dtt::CanCompute + Ping__CanCall<P> { ... }/*]*/
```

```text,pane-ir
/*[3*/SCT Call Graph:
  Ping(N) --[N > P]--> Pong(P)
  Pong(N) --[N > P]--> Ping(P)
  Composition Ping -> Pong -> Ping: N > N (strict descent ✓)
  (If Pong called Ping<N> instead: [dtt] non_termination!)/*]*/
```

</div>

Edges passing through unfinished `?name` holes are skipped (the hole itself is the pending obligation).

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

## 9. First-Class Pi ABI (`decl zfn` & `impl zfn`)

`decl zfn` mirrors the `zenum`/`zstruct` parameter-vs-index split (required because GAT impl bodies are checked under the trait's `ParamEnv`, where `Self::T` inside a trait generic argument like `TVec::Value<Self::T>` is not normalized):

- **Parameters `{ TArgs... }`** (uniform) are generic parameters on `Interface<TArgs...>`, `Intro<TArgs...>`, `Lambda<TArgs..., I>`, `Term<TArgs...>`, `Expr<TArgs...>`, `Value<TArgs...>`, `App<TArgs..., F, IArgs...>`, `App__CanCall`, and `App__LocalEval`.
- **Indices `: <Indices...>`** (applied) are associated types on `Interface` / `Intro` (with directional index equality on `Expr`), appearing only inside `IsDefEq<Self::Idx>`.

Every non-indexed `decl zfn` emits blanket argument-bound carriers **`__Arg_k: Dtt::PiArg`** and a precondition carrier **`__ApplyWhere: Dtt::PiApplyWhere`** so `impl zfn` works across crates with zero repeated bounds, zero leaked `Dtt::Evaluator: ...__CanCall`, and zero `macro_rules!`:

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

Application uses rigid `F` dispatch just like a top-level `match`: `App__CanCall<T, F, V1, V2>: Dtt::CanCompute` with `__Dtt_Out` bounded by the codomain, `impl ... for Dtt::Evaluator` requiring `<<F as Value<T>>::__PiInterface as Interface<T>>::Apply<V1, V2>: HasEval<__NF: ...>`, and the `App__LocalEval<...>` projection alias. Attachments (`impl zfn Sig { ... } for Target;`) require at least one of `Sig` or `Target` to be local to the `program!` block and emit `impl Sig::Interface<...> for Target__Lambda`; the standard library ships `TFn`, `TFn2`, `TList::{Map, Foldl, Foldr}`, `TVec::{Map, Foldl, Foldr}`, `TOption::Map`, and `TResult::{Map, MapErr}`.

---

## 10. Solver Mechanics, `rustc 1.99.1` & `-Znext-solver`

The repository pins **`rustc 1.99.1`** (edition 2024) via `rust-toolchain.toml`, and the entire kernel + macro ABI is verified under **both** the default stable solver and `RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Znext-solver"`, at default `recursion_limit = 128`:

1. **`ParamEnv` elaboration**: `X: Dom::Expr<...>` elaborates to `Term + HasEval<__NF: Value<...>>`; `X: Dom::Value<...>` elaborates to `Elim + HasEval<__NF = Self> + Gate`; `L: IsDefEq<R>` elaborates to `HasEval<__NF = Eval<R>>`; GADT ATB equalities (`V: TVec::Value<T, N := E>`) enter `ParamEnv` through directional index normalization.
2. **Rigid dispatch keeps inference bounded**: `Dtt::Evaluator`-headed `__CanCall` impls, rigid `Self` inside traits, and rigid generic scrutinees keep `ParamEnv` matching linear; nominal carriers (`Arm{Ctor}`, `Block`, `Match`, `Carrier`, `Fn<...>`) prevent `E0284` / `E0271` shadowing.
3. **Preempting `E0275` recursive overflow**: direct `let`-bound checking on `_Let_d` / `Block__CanCall` associated types and omitting evaluation on `=> !` arms prevent recursive `__CanCall` unfolding from masking real type errors (`bad_let_bound_recursive_preemption.rs` asserts `EXPECT_ABSENT: E0275` and expects the pretty `Mode::Value` diff instead).
4. **Definition-time totality**: `Dtt::BelowLookup` rejects non-structural recursive calls with `E0277` *at definition time* (`mltt_below_nonterm_grow.rs`, `mltt_below_nonterm_same_size.rs`, `mltt_below_unjustified_descent.rs`); mutual `__CanCall` supertrait cycles (`Ping <-> Pong`) never trigger rustc's fatal `E0391` before the driver's SCT pass runs, because `compat::explicit_supertrait_def_ids` reads HIR `GenericBound::Trait` paths directly.
5. **Dual-solver verification**: the entire workspace (including all **76** failing UI fixtures and all 4 showcases) is tested continuously under **both** the default stable solver and `-Znext-solver`.
