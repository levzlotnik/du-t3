# Self-Hosted Reflection (`Dtt::ExprKind`)

How does `du-t3-driver` discover every `zenum`, `zstruct`, `decl zfn`, `zfn`, match cascade, compute block, struct literal, Pi attachment, and `?name` hole across an entire Cargo dependency graph without parsing Rust source files or inspecting brittle string names?

Through **self-hosted reflection** in [`crates/du-t3-core/src/dtt/expr_kind.rs`](../../crates/du-t3-core/src/dtt/expr_kind.rs): **`Dtt::ExprKind`** is itself a full 17-constructor relational `zenum` following the exact `{formation, intro, elim, conv}` ABI!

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

## Why Relational Reflection Matters

Because every `ExprKind` constructor encodes parent/target links right in its type arguments:
- **Zero string heuristics**: `du-t3-driver` calls `tcx.all_impls(du_t3_core::Expr)` **once** in `after_expansion` and directly decodes `DefId`-typed `ExprKind<'tcx>` trees (`ZenumCtorExpr { of }`, `HoleExpr { in_zfn, enclosing }`, `PiAdapterExpr { sig, zfn }`, etc.).
- **O(1) cross-crate discovery**: upstream crates compiled with plain stable `cargo build` automatically emit `impl Expr` metadata in their `.rlib`/`.rmeta`, so downstream crates running `cargo du-t3 check` discover all upstream `du_t3::std` and library domains with zero extra metadata files.
- **Self-hosted**: `Dtt::ExprKind` itself appears in `Program<'tcx>.zenums` (so closed-world checks protect it too), while `Program::is_kernel_meta_domain` hides it from user-facing `list_program` and `suggest_arms` output.
