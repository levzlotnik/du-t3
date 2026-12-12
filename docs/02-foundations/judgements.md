# Core Judgement Traits (`du-t3-core`)

Every DTT concept in `du-t3` bottoms out in **six traits** in [`crates/du-t3-core/src/lib.rs`](../../crates/du-t3-core/src/lib.rs), re-exported through `du_t3::prelude::*` (`du_t3::setup!();`).

---

## The Six Judgements

```rust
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

/// 4. Sort of types: every DTT type is normalizable under `Eval`.
///    Open: any crate may form types.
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

---

## Why These Six Traits Are Shaped This Way

### 1. Separation of `Expr` and `Eval`
Classifying syntax (`<T as Expr>::__DttExprKind`) never triggers evaluation (`<T as Eval>::__DttEvalOut`). That lets `du-t3-driver` discover and classify every domain, constructor, application, match, block, struct literal, attachment, and `?name` hole in **one pass** over `tcx.all_impls(Expr)` — even when a crate contains unfinished holes or ill-typed `Eval` obligations!

### 2. Acyclic `Eval` (No `: Expr` Bound on `__DttEvalOut`)
Leaving `__DttEvalOut` unbounded allows `zfn`s and `decl zfn`s to return ordinary Rust types (`u32`, `&'a str`, `T: Clone`) alongside DTT values without wrapping them in a fake `Type` shell, and prevents cyclic trait-solver recursion during normalization.

### 3. Arity-1 `IsDefEq<Rhs>`
Because `IsDefEq<Rhs>` elaborates `Eval<__DttEvalOut = <Rhs as Eval>::__DttEvalOut>` directly as a supertrait, writing `L: IsDefEq<R>` in any Rust `where` clause immediately hands `rustc`'s trait solver the normalized equality between `L::__DttEvalOut` and `R::__DttEvalOut` — both for concrete ground checks (`fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}`) and for generic conversion inside `TypeCheck<T>`.

### 4. Conversion Inside `TypeCheck<T>`
Because `TypeCheck<T>` requires `InferType<Type: IsDefEq<T>>` (rather than rigid syntactic equality `InferType<Type = T>`), a term whose inferred type is `PickType::App<TBool::True, TNat::AsType, TBool::AsType>` checks seamlessly against `TNat::AsType`!

---

## The `AsTrait` Supertrait Axiom

Every domain `Dom` (`zenum`, `zstruct`, or `decl zfn`) defines a sealed point judgement trait `Dom::AsTrait<'a..., Params...>`. It **always** obeys the `AsTrait` supertrait axiom:

```rust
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

Because `TypeCheck<Dom::AsType<...>>` is always a supertrait of `Dom::AsTrait<...>`:
- Any `X: Dom::AsTrait<...>` can be passed directly where `X: TypeCheck<Dom::AsType<...>>` is expected (for instance into polymorphic `TList`, `TVec`, or `TFn`).
- Conversely, domain-specific elimination (`HasElim`) and constructor closure (`formation::Gate`) are never leaked by an unsealed `TypeCheck<T>`.
