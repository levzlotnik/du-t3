# AGENTS.md

## What this repo is

**`du-t3`** (**Dependent Uniform Type Theory in Traits**): an MLTT + NbE
(Martin-Löf type theory with normalization-by-evaluation) dependent-type layer
where **rustc itself is the kernel**. The `du_t3::program!` proc-macro lowers
surface syntax (`zenum`, `zstruct`, `decl zfn`, `zfn`, `impl zenum|zstruct Dom { zfn ... }`,
`impl zfn Sig { ... } for Target;` Pi attachments, `:=` / `Eval<L> = R` equalities,
regular Rust `fn`/`impl` rewriting, compute blocks
`{ let ...; ... }`, inline struct literals, kind-tagged `[pub] use
zfn|ctor|zenum|zstruct|(decl zfn)` imports, and named `?name` typed holes) into
the `Dom::{Term, Expr, Value}` NbE trait ABI arranged so that rustc's trait solver
performs all type checking, normalization, exhaustiveness, closure/sealing, and
determinism checks. No separate type checker exists or will be written — rustc
error codes carry DTT meaning (`E0046` = exhaustiveness / missing record item,
`E0277` = type mismatch / closure seal / typed hole / non-structural recursion
trap, `E0271` = arm field bound / projection mismatch, `E0119` = determinism,
`E0603` = seal privacy, `E0275` = recursive bound overflow preemption). Formal
theorem proving is an explicit non-goal; `du-t3` targets practical compile-time
computation, indexed structures, typestates, zero-overhead runtime
`zstruct`/`AsDynTrait` interop, and interactive IDE/agent DX. The current
specification lives in `docs/05-internals/`.

Design canon (read before nontrivial work; also buildable as an `mdBook` via `book.toml` + `docs/SUMMARY.md`):
- `README.md` & `docs/README.md` — front door and master reading guide by audience.
- `docs/01-getting-started/` — installation, quickstart walkthrough, and userspace mental model.
- `docs/02-language/` — full `du_t3::program!` language reference (`zenum` + stateful ctors, `zstruct` + GATs/defaults, `zfn` + compute blocks, `decl zfn` Pi signatures & attachments, runtime/`AsDynTrait`, `du_t3::std` & macros).
- `docs/03-patterns-and-examples/` — reusable DTT design patterns and flagship showcase walkthroughs (`examples/tensor`, `examples/registry`).
- `docs/04-tooling/` — `cargo-du-t3` CLI wrapper/queries, `?name` typed-hole refinement, LSP, 13-tool MCP, and troubleshooting.
- `docs/05-internals/` — 5 consolidated reference chapters (`foundations.md`, `macro-compiler.md`, `driver.md`, `type-theory-and-errors.md` backed by 76 UI fixtures, `architecture.md`).
- `ROADMAP.md` & `IDEAS.md` — phased plan and parked `v0.2+` directions.

## Design discipline: consult Lean 4 / Agda

Whenever unsure about how to implement a dependent-type-theory feature —
eliminators/recursors, Pi or Sigma types, indexed families, type classes,
implicit arguments — **consult Lean 4 and/or Agda first** and model the design
on their established semantics (for example `#check Nat.rec` for the recursor
shape, `#check List.map` / `#check Fin` for indexed families, or Lean's
`class`/`instance` and Agda's record modules for type classes). Then validate
the emitted Rust ABI in an isolated `semantics_probes/` workspace before
implementing it in `crates/`.

## Commands

- `cargo build` / `cargo test` at the workspace root (100% stable Rust).
- `RUSTC_BOOTSTRAP=1 cargo test -p du-t3-driver -p du-t3-lsp -p du-t3-mcp -p cargo-du-t3 --features driver`
  to build and test the `rustc_private` driver, LSP, MCP, and `cargo-du-t3`
  binary (pass `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc`
  if your default `cc` uses a different glibc than rustup's `librustc_driver.so`).

**Toolchain pin (repo dev & `cargo-du-t3` build): rustc 1.99.1, edition 2024** —
pinned by the repo-root `rust-toolchain.toml` (`channel = "1.99.1"`,
`components = ["rustc-dev", "rust-src", "rust-analyzer"]`). Downstream user
projects need no `rust-toolchain.toml`: `du-t3` is 100% stable Rust (`>= 1.99.1`),
and `cargo-du-t3` pins `RUSTC`/`RUSTDOC` to its own `BUILT_SYSROOT`
(`du_t3_driver::pin_built_toolchain`, isolating `target/du-t3` when the ambient
toolchain differs).

## Crate layout (dependency order)

- `crates/du-t3-core` (lib `du_t3_core`) — the minimal hand-written kernel: the
  7 judgement traits (`Expr` with `__DttExprKind`, `HasEval` with `__NF` plus
  the `Eval<X>` projection alias, `IsDefEq<Rhs>`, `Type`, `InferType`,
  `Normalizes`, `OfType<T>`), uniform `pub mod Unit` and `pub mod Void`
  (`Void::Absurd`), self-hosted `pub mod Dtt` (`Dtt::ExprKind` 30-constructor
  relational `zenum`, sealed `IsDomainKind` / `IsMotiveKind` / `IsMatcherKind` /
  `IsHoleEnclosingKind`, `Hole<In, Enclosing>`, the sealed computation singleton
  `Dtt::Evaluator` behind `Dtt::CanCompute` / `Dtt::ComputeBlockLayer` /
  `Dtt::PiApplyWhere`, the 26 global `Dtt::*` marker supertraits, and the
  `BelowPairType` / `BelowPair` / `BelowPairProj` / `BelowEntry` / `BelowLookup`
  course-of-values primitives),
  `pub mod prelude`, and regression teeth in `src/teeth.rs`; zero dependencies,
  never macro-emitted.
- `crates/du-t3-macros` (lib `du_t3_macros`) — the `program!` proc-macro behind
  `du_t3::program!`. Modular compiler across `tokens.rs`, `syntax/`, `parse/`
  (including the kind-tagged `[pub] use zfn|ctor|zenum|zstruct|(decl zfn)`
  parser), `analyze/` (including `analyze/recursion.rs` with
  `RecStrategy::{None, PureIh, PiMotive, BelowBRec}` and `analyze/bounds.rs`
  with the 4-mode bound translator), `ir/`, `lower/` (including
  `lower/holes.rs` for named `?name` holes, `lower/pi_motive.rs` for
  `RecStrategy::PiMotive`, and `emit/attach.rs` for Pi attachments),
  `emit/{domain,cascade}/` (including `emit/cascade/carrier.rs` for the
  topological-frontier `_Let_d` compute-block layers); `convention.rs` pins the
  ABI vocabulary, `diagnostics.rs` emits spanned `compile_error!`s. Uses
  `proc-macro2` and `quote` only — **never `syn`**. No hard dependency on
  `du-t3` (it mints tokens relying on `du_t3::prelude::*` in user scope;
  `du-t3` is only a dev-dependency used by its doctests).
- `crates/du-t3-builtins` (lib `du_t3_builtins`) — proc-macro builtins: the 2
  Peano macros (`builtin_nat_lit!`, `builtin_fin_lit!`) plus the 8
  arbitrary-precision radix macros (`builtin_nn_bin_lit!`, `builtin_bin_lit!`,
  `builtin_nn_oct_lit!`, `builtin_oct_lit!`, `builtin_nn_dec_lit!`,
  `builtin_dec_lit!`, `builtin_nn_hex_lit!`, `builtin_hex_lit!`);
  `proc-macro2` + `quote` only, no `syn`.
- `crates/du-t3` (lib `du_t3`, `#![no_std]`) — the single user-facing facade.
  Re-exports `du_t3_core::*`, `du_t3_macros::program`, `du_t3_builtins::*`,
  and defines the practical computation-focused standard library directly in
  `pub mod std` (`src/std/`, behind the default `std` feature: `TBool`, `TNat`,
  `TOrdering`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`,
  the `Map` combinators `TList::Map` / `TVec::Map` / `TOption::Map` /
  `TResult::Map` / `TResult::MapErr`, `$crate`-relative `lit!` macros, const
  `Reify` helpers; uniform `T*` prefix never shadows Rust's prelude
  `Vec`/`Option`/`Result`), plus `du_t3::setup!()` and opt-in `require-driver`
  feature.
- `crates/du-t3-corpus` (lib `du_t3_corpus`, `publish = false`) — validated
  end-to-end corpus of **passing** compilations (`src/lib.rs` split
  `du_t3::program!` blocks + cross-crate `tests/pass/*.rs`) and **failing**
  compilations (`tests/fail.rs` compiling every fixture in `tests/ui/*.rs`
  against freshly built workspace crates and asserting exact rustc error codes
  and diagnostic substrings). Depends on `du-t3` alone.
- `crates/du-t3-driver` (pure lib `du_t3_driver`; Linux/macOS Unix target when
  `--features driver` is enabled; deps: `serde` and `serde_json` only) —
  proactive `rustc_driver` verification pass and in-process `WorkspaceService`
  (version-locked to 1.99.1 via `src/compat.rs`):
  - **Phase 1 (`program/`)**: single pass over `tcx.all_impls(du_t3_core::Expr)`
    building deep-embedded `ExprKind<'tcx>` trees and typed-ID `Program<'tcx>`
    (zero string-based discovery).
  - **Typed-hole engine (`holes/`)**: 7-file deep-embedded `'tcx` engine
    (`context`, `site`, `infer`, `lattice`, `suggest`, `view`) projecting
    `HoleInfo<'tcx>` into `HoleInfoView` (`site`, `context`, `goal: { direct, indirect }`,
    `suggestions`) using rustc's own trait solver for meet-semilattice reduction
    and GADT-filtered suggestions.
  - **Phase 2A/2B (`checks/`) & Phase 3 (`emitter.rs`)**: exhaustiveness, arm
    bounds, struct lits, closed-world, structural termination (recursor-first
    `PureIh` / `PiMotive` / `BelowBRec` bodies emit zero self-calls; kept
    self-calls and mutual-recursion cycles are verified by Lee–Jones–Ben-Amram
    Size-Change Termination, skipping hole edges), targeted `InfCx` solver +
    proof-tree crawler checks (`solver.rs`, `solver_crawl.rs`), real `tcx`-level
    `IsDefEq` checks (`def_eq.rs`), named typed holes (`holes.rs`), and direct
    `Value`-param `IsDefEq` detection (`value_param_eq.rs` → `ValueParamDefEq`).
  - **In-process service (`service/`) & wire diagnostics (`diag.rs`)**:
    `WorkspaceService` runs collector/checks/queries on 16 MB worker threads
    under `COMPILER_LOCK` with in-memory `FileLoader` overlays.
- `crates/du-t3-lsp` (lib `du_t3_lsp`; `--features driver` enables `du-t3-driver/driver`
  + `lsp-server` + `lsp-types`) — stdio/in-memory Language Server over
  `WorkspaceService` with UTF-16 columns and hole quick-fix code actions.
- `crates/du-t3-mcp` (lib `du_t3_mcp`; `--features driver` enables `du-t3-driver/driver`
  + `rmcp` + `tokio` + `schemars`) — 13-tool `rmcp` Model Context Protocol server
  over `WorkspaceService` (`check`, `list_holes`, `inspect_hole`, `fill_holes`,
  `list_program`, `list_domain`, `find_by_type`, `show_definition`,
  `suggest_arms`, `inspect_goal`, `eval`, `check_eq`, `cargo_verify`).
- `crates/cargo-du-t3` (lib `cargo_du_t3`, single bin `cargo-du-t3` with
  `required-features = ["driver"]`) — top-level CLI (`src/cli/`, `assets/SKILL.md`):
  self-dispatches as `RUSTC_WORKSPACE_WRAPPER` (`exec`ing plain `rustc` on
  probes / proc-macros / non-`du-t3` crates and running `du_t3_driver::run`
  in-process with `--cfg du_t3_driver` on `du-t3` crates), forwards
  `check|test|build|clippy|doc|run` (injecting `RUSTDOCFLAGS` for `test`/`doc`),
  serves direct `--json` CLI queries (`check --json`, `list-holes`,
  `inspect-hole`, `fill-holes`, `list-program`, `list-domain`, `find-by-type`,
  `show-definition`, `suggest-arms`, `inspect-goal`, `eval` including full
  surface blocks, `check-eq`, `cargo-verify`, `init` with opt-in
  `--with-mcp`/`--with-skill` from `assets/SKILL.md`, `doctor`), and dispatches
  `lsp` -> `du_t3_lsp` and `mcp` -> `du_t3_mcp`.
- `examples/{tensor,protocol,bytecode,registry}` (`publish = false`) — four
  end-to-end flagship showcase crates depending solely on `du-t3`, verified
  under both plain stable `cargo test` and `cargo-du-t3`.

## Scratch probes (`semantics_probes/`)

- `semantics_probes/` is gitignored and holds isolated multi-crate design
  probes validated with the `.opencode/agents/semantics_probe.md` subagent.
- Keep experimental ABI explorations in `semantics_probes/` before porting
  validated changes into `crates/`.

## Testing structure

Run the five verification checks in this order (so `du-t3-driver`'s artifact
lookup sees the default-features `libdu_t3.rlib`):
1. `cargo test -p du-t3 --no-default-features`
2. `cargo clean -p du-t3 && cargo test --workspace`
3. `RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Znext-solver" cargo test --workspace`
4. `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --workspace`
5. `RUSTC_BOOTSTRAP=1 CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc cargo test -p du-t3-driver -p du-t3-lsp -p du-t3-mcp -p cargo-du-t3 --features driver`

- **Layer 1 (`crates/du-t3-core`, `crates/du-t3-macros`, `crates/du-t3`)**:
  compile-time assertions and negative teeth in `crates/du-t3-core/src/teeth.rs`,
  `du-t3-macros` doctests, and `du-t3` facade doctests (with and without `std`).
- **Layer 2 (`crates/du-t3-corpus`, `crates/du-t3/tests/std_*.rs`, `examples/*`)**:
  passing corpus (`tests/pass/*.rs`), 76-fixture failing UI suite (`tests/fail.rs`
  + `tests/ui/*.rs`), stdlib integration tests (`std_{pass,collections_pass,interop_pass,reify_pass}.rs`),
  and the 4 flagship showcase crates (runtime tests + `compile_fail` doctests).
- **Layer 3 (`crates/du-t3-driver/tests/driver/*.rs`, `crates/cargo-du-t3/tests/driver/*.rs`, `crates/cargo-du-t3/tests/snapshots/*.stderr`)**:
  in-process `run_collecting` & `run_with_program` tests, typed-hole exact +
  13-hole stress tests, single-binary `cargo-du-t3` wrapper/CLI/init/doctor/query
  tests, showcase driver checks, and 5 blessed `.stderr` snapshots.
- **Layer 4 (`crates/du-t3-lsp/tests/lsp.rs`, `crates/du-t3-mcp/tests/mcp.rs`, `crates/cargo-du-t3/tests/{lsp,mcp}_stdio.rs`, `--features driver`)**:
  in-process (`tokio::io::duplex`, `lsp_server::Connection::memory()`) and
  black-box stdio child-process (`TokioChildProcess`, `Content-Length:`) tests
  against `cargo-du-t3 mcp` and `cargo-du-t3 lsp`.

## Conventions that are easy to get wrong

- **Trait-system reflection, never string matching (and no unapproved fallbacks)**:
  `du-t3-driver` must ALWAYS obtain structural information through the trait
  system itself — `Dtt::ExprKind`, the 26 global `Dtt::*` marker supertraits
  (sealed: `Dtt::{CanCompute, ComputeBlockLayer, PiApplyWhere}`; blanket:
  `Dtt::{Intro, Elim, SmallEliminator, LargeEliminator, Term, Value,
  Motive, SmallMotive, LargeMotive, Matcher, SmallMatcher, LargeMatcher,
  LargerType, LargeInfer, Interface, PiInterface, PiArg, ComputeBlock,
  MatchInput, ArmCheck, ReturnCheck, BelowMotiveFamily, BRecStep}` plus kernel `Dtt::Expr`), `DefId`
  tables on `Program<'tcx>`, `StdDefs` `DefId`s, and `rustc`'s trait solver —
  **never** by string-matching item, trait, or module names. Do not introduce
  fallbacks of any kind anywhere in the repository without explicit user
  permission.
- **The `Dom::{Term, Expr, Value}` NbE axiom**: users write only `Dom::Value`
  inside `du_t3::program!` (`Dom::Value<...>`, `OfType<T>`, `Type`, `:=`,
  `Eval<L> = R`); the macro translates every surface bound across `Dom::Term`
  (lazy syntax: `Intro + InferType<Type: IsDefEq<AsType>>`, zero evaluation),
  `Dom::Expr` (normalizable expressions: `Dtt::Expr + Term + HasEval<__NF: Dom::Value>`),
  and `Dom::Value` (evaluated mono-safe normal forms: `Dtt::Value + Elim + HasEval<__NF = Self> + Gate`,
  used on constructors, matchers, `{Expr}__CanCall`, positional domain params, and runtime structs)
  via the 4-mode bound translator (`analyze/bounds.rs`).
  Every emitted trait inherits its `Dtt::*` marker supertrait, every emitted
  `Expr` struct gets its own dedicated `Dtt::ExprKind` constructor, and index
  equalities live on `Term` / `__NF` per `flip_value_eq` — never place two
  `HasEval::__NF` bounds on the same type (`E0284`).
- **Recursor-first recursion**: every top-level parameter-`match` `zfn` is
  classified by `analyze/recursion.rs` into `RecStrategy::{None, PureIh,
  PiMotive, BelowBRec}` (`RecStrategy::Direct` is deleted). `PureIh` and
  `PiMotive` recurse exactly 1 step through `Dom::Elim::Rec` /
  `_pi_motive::App`; depth `>= 2` or non-structural arguments lower through the
  domain's `pub mod below` (`BRecOn` / `BRecMatcher` / `BRecStep`, Lean 4
  `Nat.below`-style course-of-values), and `Dtt::BelowLookup` rejects
  non-structural recursive calls at definition time with `E0277`.
- **Docstrings only**: comments in Rust files must be docstrings (`///`, `//!`)
  only — no plain `//` or `/* */` comments anywhere in the codebase.
- **File size discipline**: keep every `.rs` file (`src/` and `tests/`) under
  1000 LoC across `crates/` and `examples/`.
- **No `syn`**: `crates/du-t3-macros` uses a hand-rolled parser over
  `proc-macro2` + `quote` only.
- **Single entry point**: users depend on `du-t3` only, open files with
  `du_t3::setup!();`, and write `du_t3::program! { ... }`. `setup!` expands to
  `use ::du_t3::prelude::*;` and deliberately never binds the name `du_t3`
  (which already resolves through the extern prelude), so it never conflicts
  with an explicit `use du_t3;` and is safe to repeat.
- **Self-contained lint allowances**: `program!` stamps
  `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` onto every
  emitted module (`emit::render::module_allow`), so `program!` blocks compile
  warning-free with **no crate-level `#![allow(...)]`**. Never reintroduce one
  in `crates/du-t3-corpus` or in documentation examples.
- **Empty `program! {}`** expands to nothing; malformed syntax expands to a
  spanned `compile_error!`.
- **`Dtt` is the kernel meta-domain name**: `du_t3::Dtt` (`Dtt::ExprKind`,
  `IsDomainKind`, `IsMotiveKind`, `IsMatcherKind`, `IsHoleEnclosingKind`,
  `Dtt::Evaluator`), `__DttExprKind` / `__NF`, the
  `[dtt]` diagnostic prefix, and `DttEmitter` / `DttCallbacks` keep their names —
  only crate, package, and macro names carry the `du-t3` / `du_t3` brand.
- **Named typed holes (`?name`)**: anonymous `?` and Rust keywords (`?type`, etc.)
  are rejected at macro-expansion time; names must be unique per `zfn` (with
  `r#` normalized) and may be reused across separate `zfn`s. Each hole lowers to
  `<zfn>::holes::<name>::Hole<Caps...>` carrying
  `Dtt::ExprKind::Hole<super::super::AsTerm, Enclosing>`.
- **Match scrutinees are expressions**, not restricted to bare identifiers:
  every `match` (top-level parameter matches, expression scrutinees, and nested
  matches) lowers uniformly through `_match_k` child modules using
  `<Scrut as Dom::Elim>::Rec<Matcher<...>>` and `Arm*__CanCall` carriers
  (`Ctor<...> => !` omits `HasEval` / `Arm*__CanCall`).
- **Kind-tagged imports inside `program!`**: `[pub] use zfn|ctor|zenum|zstruct|(decl zfn) <tree>;`
  — `use zfn` binds `Name`, `Name__CanCall`, `Name__LocalEval`, and
  `Name__Lambda`; `use ctor` binds `Name`, `Name__CanCall`, and `Name__Lambda`;
  `use zenum|zstruct|decl zfn` binds the domain module itself. `as Alias`
  re-aliases every bound name; `as _` registers the path in the
  `DomainIndexTable` without emitting a Rust `use`. Same-block `zfn`s,
  `decl zfn`s, and `zstruct` projections resolve automatically.
- **Pi attachments**: `impl[<...>] zfn Sig { TArg = Expr, ... }
  [: <Idx = Expr, ...>] [<IArgs...>] for TargetExpr [where ...];`
  requires at least one of `Sig` (a `decl zfn`) or `Target` (a `zfn` or `zenum`
  constructor) to be declared in the current `du_t3::program!` block, and emits
  `impl Sig::Interface<TArgs...> for Target__Lambda` whose `Apply` GAT is
  bounded by the blanket `Sig::intro::__Arg_k` (`Dtt::PiArg`) argument carriers
  and sealed `Dtt::Evaluator: Sig::intro::__ApplyWhere` (`Dtt::PiApplyWhere`)
  precondition, with `{ TArgs... }` as generic parameters on
  `intro::Interface<TArgs...>` and `: <Indices...>` as associated types (zero
  repeated bounds).

## Banned vocabulary and commands

The following words (and their derivatives) are banned from usage in both the codebase and in chat:
- Honesty
- Settled
- Backwards compatible (until further notice)

The following shell commands are banned from usage (enforced via `opencode.json` permissions):
- echo
- sed
- printf
- awk

`git add -A` is banned: `git add` takes explicit paths only.

File reading, searching, writing, and editing must use the opencode `Read`/`Grep`/`Write`/`Edit` tools only — never shell commands.
