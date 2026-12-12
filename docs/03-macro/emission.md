# Exact Emitted Rust ABI (`emit/`)

This page summarizes the concrete Rust items minted by `du-t3-macros` for each surface construct. Every emitted top-level module carries:

```rust
#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]
```

---

## 1. `zenum Dom<'a..., Params...>: <Indices...> -> Type`

Emitted by `emit/domain/zenum/{mod,ctor,elim}.rs` + `emit/domain/formation.rs`:

- `pub mod formation`: private `pub(super) mod seal { pub trait Sealed {} }`, `pub trait Gate<...>: seal::Sealed {}`, `pub struct AsType<...>` (`Expr<__DttExprKind = Dtt::ExprKind::Zenum>`, `Eval<__DttEvalOut = Self>`, `Type`).
- `pub mod intro`: for each constructor `Ctor<Fields...> => Dom::AsTrait<..., Idx = Expr>`, emits `pub struct Ctor<...>` implementing `seal::Sealed`, `Gate`, `Expr<__DttExprKind = Dtt::ExprKind::ZenumCtor<AsType<...>>>`, `Eval<__DttEvalOut = Self>`, and `InferType<Type = AsType<...>>`.
- `pub mod elim`: `Motive`, `Matcher` (one GAT arm per constructor), `HasElim` (carrying each index `type Idx: IdxBound;` + `type Elim<M: Matcher<...>>`).
- `pub trait AsTrait<...>: Dtt::AsTrait + formation::Gate<...> + TypeCheck<AsType<...>> + HasElim<...> + Eval {}` + blanket `impl`.
- `pub mod conv`: `impl HasElim for Ctor<...>` setting every index `type Idx = Expr;` and `type Elim<M> = M::Ctor<...>;`.
- Any items from same-block `impl Dom { ... }` (associated `zfn`s, `macro_rules!`, pass-through Rust items).

---

## 2. `zstruct Dom<'a..., Params...>`

Emitted by `emit/domain/zstruct/{mod,data,items,elim,dyn_trait}.rs`:

- `pub mod formation`: identical seal/gate/`AsType` with `Dtt::ExprKind::Zstruct`.
- `pub mod intro`:
  - `pub trait Interface<...>` containing all declared `type`, `const`, and `fn` items (preserving default bodies).
  - `pub struct Data<..., I: Interface<...>>(pub I, PhantomData<...>)` with `new`, `into_inner`, `as_inner`, `as_inner_mut`, `Deref`, `DerefMut`, plus `Sealed`, `Gate`, `Expr<__DttExprKind = Dtt::ExprKind::ZstructData<AsType<...>>>`, `Eval<__DttEvalOut = Self>`, and `InferType<Type = AsType<...>>`.
- `pub mod elim` & `pub mod conv`: single-arm `Matcher::Data<I: Interface<...>>` and `HasElim` impl for `Data<..., I>`.
- `pub trait AsTrait<...>: Dtt::AsTrait + formation::Gate<...> + TypeCheck<AsType<...>> + HasElim<...> + Eval` forwarding every `type` / `const` / `fn` item, plus `impl AsTrait for Data<..., I>`.
- `pub trait AsDynTrait<...>` collecting all dyn-compatible `&self`/`&mut self` methods + blanket `impl<..., T: AsTrait<...>> AsDynTrait<...> for T`.
- Projection aliases `pub type Field<..., C: AsTrait<...>> = <C as AsTrait<...>>::Field;` for every `type Field`.

---

## 3. `decl zfn Sig<'a..., Params...>: RetBound;`

Emitted by `emit/domain/pi.rs`:

- `pub mod formation`: seal/gate/`AsType<'a..., TypeParams...>` with `Dtt::ExprKind::Pi`.
- `pub trait Input<'a...>`: 0-generic (lifetimes only) with one associated type per type & term parameter.
- `pub trait ReturnCheck<'a...>: Input<'a...> + Dtt::Eval<__DttEvalOut: RetSelf> {}` (0-generic).
- `pub mod intro`: `pub trait Interface<'a..., TypeParams...> { type Apply<TermParams...>: Input<...> + TypeCheck<ApplyAsType<...>>; }` and `pub struct Lambda<'a..., TypeParams..., I>` (`Dtt::ExprKind::PiLambda<AsType<...>>`).
- `pub mod elim` & `pub mod conv`: single-arm `Matcher::Lambda<I>`.
- `ApplyAsType`, `ApplyMotive`, `ApplyMatcher`, `App<'a..., TypeParams..., F, TermParams...>` (`Dtt::ExprKind::PiApp<AsType<...>>`), `CanCall<...>`, and `pub type Call<...> = ...;`.

---

## 4. `zfn Name<'a..., Args...>: RetBound { ... }`

Emitted by `emit/cascade/{mod,carrier,match_,traits}.rs`:

- `pub struct AsTerm;` (`Dtt::ExprKind::Zfn`).
- `pub struct App<'a..., Args...>` (`Dtt::ExprKind::ZfnApp<AsTerm>`), implementing `Eval<__DttEvalOut = ...>`,[^app-type-impl] along with definition-time return-bound verification.
- `pub trait CanCall<'a..., Args...>` (with `type Out: RetBound;`) + `impl CanCall for ()`.
- `pub type Call<'a..., Args...> = <() as CanCall<'a..., Args...>>::Out;`.
- Child modules `_match_k`, `_block_k`, `_struct_k`, and `holes::<name>` as required by the body.

---

## 5. Attachments (`impl ... as Sig...;`)

Emitted by `emit/attach.rs`:
- Lives inside `pub mod adapters { pub mod pi_<hash> { ... } }` (inside the `decl zfn` module if declared in the same `program!` block, or in an enclosing `adapters` module for cross-crate attachments).
- Contains `pub struct Adapter<...>` (`Dtt::ExprKind::PiAdapter<Sig::AsType<...>, Fn::AsTerm>`), `impl Sig::Input`, `impl Eval`, `impl Sig::ReturnCheck`, and `impl Sig::Interface for Handle::AsTerm`.

[^app-type-impl]: When `RetBound` is `Type`, `App` also carries a conditional `impl Type for App where Self: Eval<__DttEvalOut: Type>` purely so unevaluated `App` expressions can appear directly inside `TypeCheck<T>` before normalization.
