# Trait-Solver Evaluation & Normalization

In `du-t3`, computation **is** Rust associated-type projection normalized by `rustc`'s trait solver. Every construct evaluates through the same small set of primitives: `Eval`, `HasElim::Elim`, `CanCall`/`Call`, `ArmCheck`, and `ReturnCheck`.

---

## 1. Canonical Values Are Self-Evaluating

Every canonical constructor (`Nat::Zero`, `Nat::Succ<N>`), type former (`Nat::AsType`), record carrier (`Config::Data<I>`), and lambda (`Sig::Lambda<..., F>`) implements:

```rust
impl Eval for Nat::Zero {
    type __DttEvalOut = Self;
}
```

So canonical terms are already in weak-head normal form (WHNF): `<T as Eval>::__DttEvalOut == T`.

---

## 2. Function Applications (`App`, `Eval`, `CanCall`, `Call`)

For a `zfn Add<A: Nat::AsTrait, B: Nat::AsTrait>: Nat::AsTrait { ... }`, the macro emits:

1. **`Add::App<A, B>`** — an unevaluated carrier struct implementing `Expr<__DttExprKind = Dtt::ExprKind::ZfnApp<Add::AsTerm>>`.
2. **`impl<A: Nat::AsTrait, B: Nat::AsTrait> Eval for Add::App<A, B>`** (with any recursive call preconditions in its `where` clause), setting `type __DttEvalOut = ...;`.
3. **Definition-time return check**: a sealed check ensuring the body's evaluated output actually satisfies `RetBound` (`Nat::AsTrait`) universally in `Add`'s own generic environment — not only when called at concrete arguments.
4. **`Add::CanCall<A, B>`** — a public marker trait (`pub trait CanCall<A, B> { type Out: Nat::AsTrait; }`) implemented for `()` whenever `Add::App<A, B>: Eval<__DttEvalOut: Nat::AsTrait>`.
5. **`Add::Call<A, B>`** — the concise public type alias `<() as CanCall<A, B>>::Out` (or `<App<A, B> as Eval>::__DttEvalOut` where direct projection applies).

---

## 3. Eliminating via `HasElim::Elim<M: Matcher>`

Every `match` expression lowers into a private child module `_match_k` containing:
- **`MatchAsType`** (`Dtt::ExprKind::InternalType`) and **`Motive`** (`Dtt::ExprKind::Motive<Dom>`) — a constant motive mapping every point of `Dom` to `MatchAsType`.
- **`Arm{Ctor}<Captures..., Fields...>`** (`Dtt::ExprKind::MatchArm<...>`) — one zero-sized carrier struct per match arm, implementing `InferType<Type = MatchAsType>`, `Eval` (reducing to the arm's RHS expression), and **`ArmCheck`** (verifying `<Arm{Ctor} as Eval>::__DttEvalOut: RetBound` at definition time).
  - For an impossible arm `Ctor<...> => !`, `Arm{Ctor}` still satisfies `InferType<Type = MatchAsType>` so `Matcher` stays exhaustive, while deliberately **omitting** `Eval` and `ArmCheck`.
- **`Matcher<Captures...>`** (`Dtt::ExprKind::Matcher<Dom, Motive>`) — implements `Dom::Matcher`, assigning `type {Ctor}<Fields...> = Arm{Ctor}<Captures..., Fields...>;` for every constructor.

When `rustc` normalizes `<Scrut as Dom::HasElim>::Elim<_match_k::Matcher<Captures...>>`:
1. `Dom::conv` reduces `<Ctor<Fields...> as HasElim>::Elim<M>` to `M::Ctor<Fields...>`, which is `Arm{Ctor}<Captures..., Fields...>`.
2. Because `Arm{Ctor}` is a nominal struct (not yet evaluated), **only the selected arm** is handed to `Eval`! Unselected branches (including recursive branches on `Zero`, or impossible `=> !` branches) are **never evaluated**.
3. Evaluating `<Arm{Ctor} as Eval>::__DttEvalOut` yields the final result.

This two-step separation (`HasElim::Elim` selects an unevaluated `Arm{Ctor}` carrier; `Eval` reduces only the chosen carrier) is why `du-t3` achieves **lazy branch evaluation**, **sound impossible arms (`=> !`)**, and **clean termination** without eager branch blowup.

---

## 4. First-Class Pi Application (`decl zfn` & `ReturnCheck`)

A `decl zfn Sig<'a..., Params...>: RetBound;` splits its parameters into `: Type` parameters (indexing `Sig::AsType` / `Sig::AsTrait`) and term parameters (applied per call), while keeping `Input` and `ReturnCheck` **strictly 0-generic** (lifetimes only) with all parameters carried as associated types on `Input`:

```rust
pub trait Input<'a...> {
    type A: Type;
    type B: Type;
    type X: TypeCheck<Self::A>;
}

pub trait ReturnCheck<'a...>: Input<'a...> + Dtt::Eval<__DttEvalOut: TypeCheck<Self::B>> {}
```

When an ad-hoc attachment `impl<...> Fn<...> as Sig<...>(...);` connects a standalone `zfn` to `Sig`, it emits an adapter struct inside `adapters::pi_<hash>` implementing `Sig::Input`, `Eval` (delegating to `Fn::App<...>`), and `Sig::ReturnCheck`. Calling `Sig::Call<TypeArgs..., F, TermArgs...>` (via `Sig::App<...>`) dispatches through `Sig::HasElim` (`ApplyMatcher`) to the lambda's `Interface::Apply<TermArgs...>`, evaluating cleanly through `Eval`.
