# Lowering & Desugarings (`lower/` & `analyze/`)

Before emitting Rust tokens, `du-t3-macros` lowers every rich surface construct (`match`, `{ let ...; ... }`, inline `zstruct` literals, `?name` holes, and ad-hoc Pi attachments) into uniform nominal carriers that `rustc` can normalize without projection blowup and `du-t3-driver` can reflect via `Dtt::ExprKind`.

---

## 1. Match Cascades (`_match_k`)

Every `match` (top-level, expression-scrutinee, or arbitrarily nested) lowers uniformly into a child module `pub mod _match_k` (`k = 0, 1, ...`) inside the enclosing `zfn` module:

- **Captures (`analyze/capture.rs`)**: Computes the exact subset of ambient lifetimes, parameters, and `let`-bound variables referenced inside the match (plus any ATB indices on the scrutinee) so `_match_k` carries only the needed context.
- **Motive & Matcher**:
  - `MatchAsType` (`Dtt::ExprKind::InternalType`)
  - `Motive` (`Dtt::ExprKind::Motive<Dom>`) mapping every point to `MatchAsType`
  - `Matcher<Caps...>` (`Dtt::ExprKind::Matcher<Dom, Motive>`) implementing `Dom::Matcher`
- **Arm carriers**: For each arm `Ctor<Fields...> => Body`:
  - Emits `Arm{Ctor}<Caps..., Fields...>` (`Dtt::ExprKind::MatchArm<Dom, Motive, Matcher>`).
  - Implements `InferType<Type = MatchAsType>`.
  - Unless the arm is impossible (`=> !`), implements `Eval` (reducing to the lowered arm `Body`) and `ArmCheck` (verifying `<Self as Eval>::__DttEvalOut: RetBound`).
- **Scrutinee dispatch**: The enclosing carrier evaluates `<Scrut as Dom::HasElim>::Elim<_match_k::Matcher<Caps...>>` and then evaluates the resulting `Arm{Ctor}` via `Eval`.

---

## 2. Compute Blocks (`_block_k`)

A compute block `{ let X1: B1 = E1; let X2: B2 = E2; Tail }` lowers into `pub mod _block_k`:
- Emits `pub struct LocalCapture<Caps...>` tagged with `Dtt::ExprKind::Block<__fn::AsTerm>`.
- Implements a local `ComputeBlock` trait whose associated types are `type X1: B1 = E1;`, `type X2: B2 = E2;`, and `type __Return = Tail;`.
- Sequential `let`s can reference earlier `let`s via `Self::X1`, and a tail `match` can even infer its scrutinee type directly from an earlier `let`'s bound (`let Once: Mode::AsTrait = ...; match Once { ... }`).

---

## 3. Inline Struct Literals (`_struct_k`)

Every inline `Dom::AsTrait<Args...> { ... }` (whether in a `zfn` body, match arm, `let` RHS, or nested inside a constructor/call argument — hoisted by `analyze/inline_lit.rs`) lowers into `pub mod _struct_k`:
- Emits `pub struct Carrier<Caps...>` tagged with `Dtt::ExprKind::StructCarrier<Dom::AsType<Args...>>`.
- Implements `Dom::Interface<Args...>` on `Carrier<Caps...>` with the user's `type`, `const`, and `fn` items.
- The expression position evaluates to `Dom::Data<Args..., _struct_k::Carrier<Caps...>>`.

---

## 4. Named Typed Holes (`lower/holes.rs`)

During lowering, `lower/holes.rs` scans every expression position inside a `zfn`:
1. Rejects anonymous `?` (`hole_anonymous_rejected.rs`) and any Rust keyword (`hole_keyword_rejected.rs`, e.g. `?type`).
2. Normalizes raw identifiers (`r#x` → `x`) and rejects duplicate names within the same `zfn` (`hole_duplicate_rejected.rs`, `hole_raw_duplicate_rejected.rs`).
3. Emits a child module `<zfn>::holes::<name>` containing:
   ```rust
   pub struct Hole<Caps...>(PhantomData<...>);
   impl<Caps...> Dtt::Expr for Hole<Caps...> {
       type __DttExprKind = Dtt::ExprKind::Hole<super::super::AsTerm, EnclosingCarrier>;
   }
   ```
   where `EnclosingCarrier` is the exact innermost `IsHoleEnclosingKind` carrier (`ZfnApp`, `MatchArm`, `Matcher`, `Block`, or `StructCarrier`)!
4. Deliberately emits **no `Eval` and no `InferType`** on `Hole<Caps...>`, so plain `rustc` rejects unfinished holes with `E0277` while `du-t3-driver`'s `holes/` engine inspects `Hole<Caps...>`'s exact `Enclosing` carrier and backwards-infers all direct + indirect obligations.

---

## 5. Ad-Hoc Pi Attachments (`lower/attach.rs`)

Each `impl<Params...> [Handle =] Zfn<Args...> as Sig<TypeCell = Expr>(TermCell = Param) [where ...];` lowers into `adapters::pi_<hash>` (deterministic FNV hash over handle + signature + target + bindings):
- If a named handle `Handle = ...` is given, emits `pub mod Handle { pub struct AsTerm; impl Expr ... }` with `Dtt::ExprKind::Zfn`.
- Emits `Adapter<Params...>` tagged with `Dtt::ExprKind::PiAdapter<Sig::AsType<...>, Fn::AsTerm>`.
- Implements `Sig::Input`, `Eval` (delegating to `Zfn::App<Args...>`), and `Sig::ReturnCheck` (verifying the return bound — including dependent codomains — at attachment definition time).
- Implements `Sig::Interface<TypeBindings...>` on the handle's `AsTerm` so callers can pass `Sig::Lambda<TypeBindings..., Handle::AsTerm>`.
- Rejects parameters that appear only inside an associated-type projection (`attach_projection_only_param.rs`) where `rustc` could not unify the `Input` cell.
