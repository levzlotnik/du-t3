# Self-Hosted Reflection (`Dtt::ExprKind` & Global `Dtt::*` Markers)

How does `du-t3-driver` discover every `zenum`, `zstruct`, `decl zfn`, `zfn`, match cascade, compute block, struct literal, Pi attachment, `?name` hole, and every emitted ABI trait across an entire Cargo dependency graph **without parsing Rust source files or matching a single string name**?

Through two complementary, self-hosted reflection mechanisms in `crates/du-t3-core/src/dtt/`:
1. **`Dtt::ExprKind`** ([`expr_kind.rs`](../../crates/du-t3-core/src/dtt/expr_kind.rs)) — a full 17-constructor relational `zenum` classifying every DTT **struct** via `impl Expr`.
2. **10 Global `Dtt::*` Marker Supertraits** ([`mod.rs`](../../crates/du-t3-core/src/dtt/mod.rs)) — empty blanket-implemented supertraits classifying every emitted DTT **trait** via `rustc`'s own trait hierarchy.

---

## The 17 Relational Constructors of `Dtt::ExprKind`

Every DTT struct emitted by `du_t3::program!` (or hand-written in `du-t3-core`) implements `Expr` with one of these 17 relational kind tags:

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

---

## Sealed Sub-Kind Markers

Two sealed marker traits in `Dtt::ExprKind` enforce relational well-formedness directly inside `rustc`:

1. **`IsDomainKind`** — implemented **only** for `Zenum`, `Zstruct`, and `Pi`. Any `Motive<Dom>`, `Matcher<Dom, Of>`, or `MatchArm<Dom, M, Of>` is type-checked by `rustc` to reference an actual domain type former.
2. **`IsHoleEnclosingKind`** — implemented **only** for the 5 expression kinds that can directly enclose a named typed hole:
   - `ZfnApp<Fn>` (top-level `zfn` body)
   - `MatchArm<Dom, M, Of>` (RHS of a match arm)
   - `Matcher<Dom, Of>` (scrutinee of a match)
   - `Block<In>` (`let` RHS or tail of a `{ let ...; ... }` block)
   - `StructCarrier<Of>` (`type` field or type argument of an inline `zstruct` literal)

---

## The 10 Global `Dtt::*` Marker Supertraits

`Dtt::ExprKind` classifies every DTT **struct**, while 10 empty blanket-implemented marker traits in [`crates/du-t3-core/src/dtt/mod.rs`](../../crates/du-t3-core/src/dtt/mod.rs) (`impl<T: ?Sized> Dtt::* for T {}`) classify every DTT **trait**:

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

Because every marker carries a blanket `impl<T: ?Sized>`, adding them as supertraits requires zero extra impls in user code while letting `du-t3-driver` discover every domain and helper trait across the entire crate graph directly via `rustc`'s `explicit_super_clauses_of` — never via `find_child(..., "HasElim")` or `item_name().as_str()`.

---

## Why Trait-System Reflection Matters

Because both structs (`Dtt::ExprKind`) and traits (the 10 `Dtt::*` markers) encode their exact DTT role and parent/target links right inside `rustc`'s type system:
- **Zero string heuristics**: `du-t3-driver` queries `explicit_super_clauses_of` across crate traits and `tcx.all_impls(du_t3_core::Expr)` **once** in `after_expansion`, decoding pure `DefId`-typed `GlobalTraits` and `ExprKind<'tcx>` trees (`ZenumCtorExpr { of }`, `HoleExpr { owner, enclosing }`, `PiAdapterExpr { sig, fn_term }`, etc.).
- **O(1) cross-crate discovery**: upstream crates compiled with plain stable `cargo build` automatically emit `impl Expr` and supertrait metadata in their `.rlib`/`.rmeta`, so downstream crates running `cargo du-t3 check` discover all upstream `du_t3::std` and library domains with zero extra metadata files.
- **Self-hosted**: `Dtt::ExprKind` itself appears in `Program<'tcx>.zenums` (and inherits `Dtt::{AsTrait, Motive, Matcher, HasElim}`, so closed-world and eliminator checks cover it too), while `Program::is_kernel_meta_domain` hides it from user-facing `list_program` and `suggest_arms` output.
