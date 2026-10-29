# T2 — The `dtt-macros` skeleton (parse-only)

**Depends on:** T1. **Writes:** everything under `crates/dtt-macros/src/` per the layout
in `full_project.md` §`dtt-macros`. Nothing else.

## Canon (read first)

- `full_project.md` §`dtt-macros` — the module layout, the phase pipeline, the principles.
- `tmp/probe-16/pos.rs` — the source of the fixed-name inventory for `convention.rs`.
- The zenum-side names (Intro, promotion blanket, elim hooks) — per `FINDINGS.md` §2.
- `dtt_design.md` — the surface grammar BNF (node productions, bounds, coords).
- `some_thoughts.md` — the argument parse rules (needed for the `BoundRhs` shape only;
  the fold itself is T5).

## Spec

Build the full module skeleton per `full_project.md`. Phase-1 only — **no analysis, no
emission**, beyond what parsing requires.

1. `src/lib.rs` — thin: `#[proc_macro] pub fn dtt(input: TokenStream) -> TokenStream`
   = parse → on success, a spanned `compile_error!("not yet emitted: <kind>")` per node
   (constant per node kind, carrying the node's span); on parse error, the spanned
   `diagnostics` error. An **empty** `dtt! {}` expands to nothing.
2. `src/syntax/` — the surface AST types, one per syntax node:
   - `mod.rs`: `DttBlock { nodes: Vec<Node>, span }`, `Node` enum
     (`Zenum | Zstruct | DeclZfn | Zfn | Theorem | Proof`).
   - `telescope.rs`: `Telescope(Vec<Bound>)`, `Bound { ident, rhs }`,
     `BoundRhs` (`Universe | Type(LevelExpr-ish) | TypeCheck(Expr) | AsTrait(AsTraitRef) |
     EqSugar(Expr, Expr)`), `PatBinding`.
   - `expr.rs`: `Expr` (`Ident | SelfPath | Qualified { path, args } | Apply { path, args }`),
     `Path`, `Coord { ident, expr }`, `AsTraitRef`, `Level` (`L0 | L1 | L2 | LProp`).
   - `zenum.rs`: `ZenumDef { name, telescope, level, ctors }`, `Ctor { name, args, target }`.
   - `zstruct.rs`: `ZstructDef { name, telescope, level, members }`,
     `Member` (`TypeField | ConstField | FnMember | GatMember`).
   - `decl_zfn.rs`: `DeclZfnDef { name, telescope, codomain }`, `Codomain` (`AsTrait | EqSugar`).
   - `zfn.rs`: `ZfnDef { target, restated_telescope, body }`, `ZfnBody`,
     `Match { scrutinee, scrutinee_ty, arms }`, `Arm { pattern, rhs }`, `CtorPattern`.
   - `proof.rs`: `TheoremDef`, `ProofDef` — types now so the grammar is pinned; parsing
     them is in-scope, emission permanently deferred to T9.
   Every type carries a `Span`.
3. `src/parse/` — `cursor.rs` (a `Cursor` over `proc_macro2::TokenStream`: peek/expect/eat
   helpers, span capture) + one submodule per node kind; textbook recursive descent,
   one function per production in `dtt_design.md`'s BNF. Parse ALL six node kinds' heads
   and bodies into the syntax types.
4. `src/convention.rs` — every fixed emitted name as a constant or small builder:
   submodules (`formation`, `intro`, `elim`, `conv`), traits (`Gate`, `AsTrait`, `AsType`,
   `AsProp`, `Domain`, `Interface`, `Lambda`, `Compute`, `TypeMotive`, `TypeFamily`,
   `TypeMotiveDomain`, `Intro`, `{Type,Prop}Motive`, `{Type,Prop}Family`, `Ind`),
   members (`sealed`, `Seal`), minted idents (`M`, `InputRec`, `Arm__`, `CapMotive`,
   `Capture`, `Fn`, `Apply`, `InU`). Cross-check every constant against the probe
   artifacts — this file is the ABI; typos here are protocol violations.
5. `src/analyze/`, `src/plan/`, `src/emit/` — directory skeletons with `mod.rs` stubs
   (module-per-node-kind files created empty), so later tasks only fill files.
6. `src/diagnostics.rs` — `Spanned<Error>` + per-phase error kinds + `to_compile_errors()`.

## Acceptance

- `cargo build` green; `cargo test -p dtt-macros` green.
- Unit tests: empty block OK; each node kind parses (a worked fixture per kind — reuse the
  surface examples from `dtt_design.md` and `some_thoughts.md`); a malformed bound errors
  with the offending span.
- `dtt!` invoked with each node kind compiles to the "not yet emitted" error (verify via
  a `dtt-corpus`-side `tests/ui` trial or a doc test — pick the lightest mechanism).
- Every `convention.rs` constant exists verbatim in some probe artifact (grep-verified).

## Report

Module inventory; the convention constants list with their probe sources; parser test
coverage summary; deviations.
