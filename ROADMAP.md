# `du-t3` Roadmap

`du-t3` is a dependent-type-theory layer embedded in Rust where **`rustc` itself is the kernel**: `du_t3::program!` lowers surface syntax (`zenum`, `zstruct`, `decl zfn`, `zfn`, `impl Dom { ... }`, `impl zfn Sig { ... } for Target;` Pi attachments, compute blocks `{ let ...; ... }`, and named `?name` typed holes) into the two-color (`Expr` | `Value`) trait ABI of the MLTT + NbE kernel (`Term` / `Value` / `Canonical` judgements over `HasEval` / `Eval` / `IsDefEq`) checked directly by `rustc`'s trait solver. See [`README.md`](README.md) and [`docs/README.md`](docs/README.md) for the complete 5-part userspace-first `mdBook` documentation (`docs/01-getting-started/` .. `docs/05-internals/`), and [`semantics_overhaul.md`](semantics_overhaul.md) for the blessed semantics specification.

**Scope focus**: Deeply correct, ergonomic **type-level computation** and **runtime Rust interop** (indexed data structures, stateful records, dyn-compatible dispatch, lifetimes, Lean-4-faithful Pi/Sigma, and first-class compiler/IDE/agent tooling). Formal theorem proving (`Eq` proof combinators, `Not`, `Decidable`, etc.) is intentionally postponed indefinitely until the rest of the language and tooling mature.

**Design discipline**: Whenever designing a dependent-type-theory construct (Pi, Sigma, indexed families, eliminators), consult **Lean 4** and/or **Agda** (e.g., `#check {Domain}.rec`) and validate the emitted Rust ABI in an isolated `semantics_probes/` workspace before implementing in `crates/`.

---

## Step 0 — Rebrand & Single-Entrypoint Facade (`du-t3`) — Done

Make `du-t3` a single, idiomatic Cargo dependency (`du-t3 = "0.1"`) with minimal per-file boilerplate.

- [x] **Idiomatic crate layout** (matching `serde` + `serde_derive` / `tokio` + `tokio-macros`):
  - `crates/du-t3` (lib `du_t3`): single user-facing facade re-exporting `du_t3_core::*`, `du_t3_macros::program`, builtins, `du_t3::setup!()`, and `du_t3::std`.
  - `crates/du-t3-macros`: proc-macro crate exporting `#[proc_macro] pub fn program(...)`. No dependency on `du-t3`.
  - `crates/du-t3-driver`: `rustc_driver` pass discovering every DTT domain through the trait system itself (`tcx.all_impls(du_t3_core::Expr)` + the sealed `Dtt::*` marker supertraits — never string matching).
  - `crates/du-t3-corpus`: workspace passing + UI-failing test suite (`publish = false`).
- [x] **Ergonomic boilerplate**:
  - `du_t3::setup!();` at the top of a file expands to `use ::du_t3::prelude::*;`. `du_t3::...` paths already resolve through the extern prelude, so `setup!` deliberately does not bind the name `du_t3` — emitting `use ::du_t3;` would collide with an explicit `use du_t3;` (or a repeated `setup!`) with `E0252`.
  - `du_t3::program!` stamps `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` onto every emitted top-level module so users never need crate-wide `#![allow(...)]` for `du_t3::program!` definitions.
- [x] **Docs & agent guidelines**:
  - Updated `AGENTS.md` (with Lean 4 / Agda consultation guideline), `DESIGN.md`, `DIAGNOSTICS.md`, and `docs/`.

---

## Phase 1 — Surface Ergonomics, Practical Standard Library & Macro Modularization — Done

Remove day-to-day friction in `du_t3::program!` and ship batteries-included computational building blocks.

### 1.1 Surface Language Improvements (`du-t3-macros`)
- [x] **Inferred `match` types**: Make `as Dom::Value<...>` optional when matching an in-scope variable whose type is already in `ambient` (including inferring ATB index bindings `Idx = Scrut::Idx`). Keep explicit `as ...` for compound expression scrutinees or overrides.
- [x] **Full body composition**:
  - Lift the `parse_braced_body` tail restriction (`Body::Lets(Vec<Let>, Box<Body>)`) so `{ let ...; match ... }` and `{ let ...; Dom::Value { ... } }` compose cleanly.
  - Support inline `StructLit` in expression positions (constructor args, call args, `let` RHSs).
- [x] **Ordinary Rust types & traits in parameter lists**:
  - Make `: Bound` optional in `parse_params` (`<T>` unbounded or `<T: MyRustTrait>`), generalizing Rust trait interop to `zenum`, `zstruct`, `decl zfn`, and `zfn` parameters without any artificial `Type` wrapper.
- [x] **Explicit `where` clauses**:
  - Support trailing `where ...` bounds on `zfn`, `decl zfn`, `zstruct`, and `impl zfn` attachments (for `IsDefEq<...>`, Rust trait bounds, and complex preconditions).
- [x] **Module-attached `impl Dom { ... }` blocks & custom macros**:
  - `impl Dom { ... }` / `impl<Params...> Dom<Params...> { ... }` inside the same `du_t3::program!` block as `zenum Dom` / `zstruct Dom` (rejecting any target not declared in that block).
  - Supports `[pub] macro_rules! name { ... }` (cross-crate `pub` via hidden disambiguated `#[macro_export]` + `pub use`), associated `zfn` with `Self` receiver sugar (`Self` → `__Self: Dom::Value<...>`), and pass-through Rust items (`pub fn`, `pub const`, `pub type`, trait `impl`s; `const` / `static` / `type` items end at their `;`, so shift operators and brace initializers pass through intact).
- [x] **Kind-tagged imports**: `[pub] use zfn|ctor|zenum|zstruct|(decl zfn) <tree>;` binds exactly the right handles per kind (`use zfn` → `Name`, `Name__CanCall`, `Name__LocalEval`, `Name__Lambda`; `use ctor` → `Name`, `Name__CanCall`, `Name__Lambda`; domains/signatures bind the module itself), with `as Alias` / `as _` support.
- [x] **Builtins & literal macros (`du-t3-builtins`)**:
  - Dedicated proc-macro crate `crates/du-t3-builtins` with **10** builtin literal macros (no `syn`): the 2 Peano macros (`builtin_nat_lit!`, `builtin_fin_lit!`) plus 8 arbitrary-precision radix macros (`builtin_nn_bin_lit!`, `builtin_bin_lit!`, `builtin_nn_oct_lit!`, `builtin_oct_lit!`, `builtin_nn_dec_lit!`, `builtin_dec_lit!`, `builtin_nn_hex_lit!`, `builtin_hex_lit!`) — up to 4096 bits, LSB-first constructor order, no `u128` cap.
  - Ergonomic stdlib literal macros built via `impl Dom { pub macro_rules! lit ... }`: `TNat::lit!(4)`, `TFin::lit!(2 below 5)`, `TList::lit![T; A, B, C]`, `TVec::lit![T; A, B, C]`, all `$crate`-relative so they expand from any crate without imports.

### 1.2 Practical Standard Library (re-exported as `du_t3::std`) — Done
Clean crate graph keeping `du-t3` as the single user dependency:
- [x] `crates/du-t3-core`: minimal hand-written kernel — the 7 judgement traits (`Expr`, `HasEval` with the `Eval<X>` projection alias, `IsDefEq`, `Type`, `InferType`, `NormalForm`, `OfType`), `Unit`, `Void`, the self-hosted `Dtt` meta-domain, and `prelude` — re-exported wholesale by the facade.
- [x] `crates/du-t3-builtins`: builtin literal proc-macros (10, see above).
- [x] `crates/du-t3/src/std`: the standard library written entirely in `du_t3::program!` using `impl Dom` associated operations (re-exported by `du-t3` as `du_t3::std` behind the default `std` feature; `du-t3` builds without it via `--no-default-features`). It is computation-focused only — no `Eq`, `Not`-as-logic, or `Decidable`.
- [x] **Core primitives** (uniform `T*` prefix so `use du_t3::std::*;` never shadows Rust's prelude): `TBool` (`And`, `Or`, `Not`, `If`, `IfType`), `TNat` (`Add`, `Mul`, `Sub`, `Pred`, `EqNat`, `Lt`, `Le`, `Min`, `Max`, `Cmp`, `lit!(n)`), `TOrdering` (`IsLess`, `IsEqual`, `IsGreater`, `Reverse`), `TOption` (`IsSome`, `Map`, `UnwrapOr`), `TResult` (`IsOk`, `Map`, `MapErr`), `TPair` (`Swap`).
- [x] **Indexed collections**: `TList<T>` (`Append`, `Length`, `Map`, `Snoc`, `Reverse`, `lit![T; ...]`), `TVec<T>: <N: TNat::Value> -> Type` (`Append`, `Head`, `Tail`, `Zip`, `Map`, `Snoc`, `Reverse`, `Index`, `lit![T; ...]`), `TFin: <N: TNat::Value> -> Type` (`lit!(idx below bound)`). `TVec::Index` matches on its `TFin` index, so it is structurally terminating with no equality reasoning; `TVec::Reverse` is defined through `Snoc` and preserves the length definitionally.
- [x] **`TFn`**: the one `decl zfn` signature (`decl zfn TFn { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;`) shared by every `Map` operation, so the functions are first-class, interchangeable terms.
- Verification: `du_t3::std` compiles cleanly under `du-t3-driver` (exhaustiveness, strict arm bounds, explicit ATB bindings, closed world, structural termination, and the Phase 2B solver checks), covered by the std integration tests (`crates/du-t3/tests/std_*.rs`) and driver tests.
- [x] **Macro crate modularization**: decomposed `crates/du-t3-macros/src/` into focused modules (`tokens.rs`, `syntax/`, `parse/`, `analyze/` including `recursion.rs` + `bounds.rs`, `ir/`, `lower/` including `holes.rs` + `pi_motive.rs` + `attach.rs`, `emit/{domain,cascade}/`) with strict layer boundaries and zero `analyze → parse/emit` leaks.

---

## Phase 2 — Runtime Rust Interop, Lifetimes & Lean-4-Faithful Pi / Sigma

Bridge compile-time type-level computation seamlessly to stateful runtime Rust, keeping the core language strictly minimal (4 constructs: `zenum`, `zstruct`, `decl zfn`, `zfn` + `impl Dom`).

### 2.1 `zstruct` 2.0 & Runtime Interop — Done
- [x] **Stateful `Data<..., I>(pub I)` newtype**:
  - [x] Wrap a real owned value `I` (still zero-sized when `I` is a ZST, so zero overhead for pure type-level records).
  - [x] Emit `Data::new(inner: I) -> Self`, `Data::into_inner(self) -> I`, `as_inner` / `as_inner_mut`, and `Deref` / `DerefMut`.
- [x] **Instance methods & auto-emitted `AsDynTrait`**:
  - [x] Support `&self`, `&mut self`, `self`, `mut self`, `&'a self`, and `&'a mut self` methods inside `zstruct`, alongside receiverless associated `fn`s.
  - [x] Automatically emit `Dom::AsDynTrait<...>` collecting all dyn-compatible methods + blanket `impl<..., T: Canonical<...>> AsDynTrait<...> for T` for heterogeneous runtime storage (`Vec<Box<dyn Handler::AsDynTrait>>`, `&'static dyn Schema::AsDynTrait`).
- [x] **Module-attached items & runtime reification**:
  - [x] Default method bodies in `zstruct` (inherited or overridden by an `Interface` impl) and user `impl` blocks attached to generated modules.
  - [x] Runtime reification helpers lifting compile-time terms into runtime values/consts (`TNat::to_usize`, `TBool::to_bool`, `TOrdering::to_ordering`, `TFin::to_usize` / `TFin::bound`, and `TVec` length reification). *(Generated runtime `enum`s for finite `zenum`s remain a future extension.)*
- [x] **Lifetimes (`'a`) as first-class parameters**:
  - [x] Permit lifetime parameters (`'a`, `'a: 'b`) on `zenum`, `zstruct`, `decl zfn`, `zfn`, and `impl<'a, ...> Dom<'a, ...>`, ordered before type parameters everywhere (`AsType<'a, ...>`, `Value<'a, ...>`, `Canonical<'a, ...>`, `Interface`, `Data`, `AsDynTrait<'a, ...>`, `Elim`, `Motive`, `Matcher`, `Lambda`, `App`, `__CanCall`, `__LocalEval`, and captures).
  - [x] PhantomData spells a lifetime as `&'a ()`; captures thread ambient lifetimes through `_match_k` / `_block_k` / `_struct_k`, and `du-t3-driver` skips lifetime generic arguments without panicking.
  - [x] Enables zero-copy borrowed records (`Borrowed<'a>` returning `&'a str`) and lifetime-scoped typestate handles.

### 2.2 Pi & Sigma Verification (Lean 4 Aligned) — Done
Following Lean 4's kernel discipline:
- [x] **No `zclass` / `zimpl` domain kind**: type classes are ordinary `zstruct` dictionaries passed explicitly as arguments (optionally paired with a plain Rust trait impl on `T` for Rust-coherent canonical lookup).
- [x] **No ATB-indexed `zstruct` syntax**: `zstruct` (= Lean `structure`) takes uniform `<Params...>` and dependent fields only; only `zenum` (= Lean `inductive`) takes varying `: <Indices...> -> Type`.
- [x] **Pi & Sigma completeness tests & polish** (landed with the MLTT + NbE overhaul — see Phase 5):
  - Corpus + driver tests for dependent `decl zfn` (`decl zfn DepPi {} <N: TNat::Value> -> OfType<Fam<N>>;`, indexed `AppendSig`, and `Sig::App<...>` / `Sig::Lambda<...>` calls) and dependent-field Sigma `zstruct`s (`type Len: TNat::Value; type Items: TVec::Value<T, N = Self::Len>;`), plus `impl zfn Sig { ... } for Target;` attachments with cross-crate `__Arg_k` / `__ApplyWhere` carriers (`crates/du-t3-corpus/tests/pass/{pi_types,attachments}.rs`).

---

## Phase 3 — Driver Distribution, Pretty Diagnostics, MCP & LSP — Done

Turn `du-t3-driver`'s `Program<'tcx>` + `InfCx` machinery into a first-class interactive developer experience for both humans and AI agents.

### 3.1 Seamless Build Integration (`du-t3-driver` + `cargo-du-t3`) — Done
- [x] **Thin passthrough shim**:
  - Zero-`rustc_private` front binary that inspects `argv`; if `--extern du_t3=` / `du_t3_core=` is absent (or it's a Cargo probe / build script / proc-macro), immediately `exec`s `argv[1]` (real `rustc`) with zero overhead and zero toolchain coupling.
  - When `--extern du_t3=` / `du_t3_core=` is present (or `DU_T3_DRIVER_FORCE=1`), dispatches to the full Phase 1/2A/2B/3 pass.
- [x] **Two idiomatic integration modes**:
  - **Automatic `cargo build` / `rust-analyzer`** via per-repo `.cargo/config.toml` (`[build] rustc-workspace-wrapper = "cargo-du-t3"`).
  - **Zero-config CLI** via `cargo-du-t3` (`cargo du-t3 check`, `cargo du-t3 test`, `cargo du-t3 build`, `cargo du-t3 mcp`, `cargo du-t3 lsp`).
- [x] **Opt-in `require-driver` feature** on `du-t3` (enforced via `du_t3::setup!()` so it works cleanly across external path/registry deps under `RUSTC_WORKSPACE_WRAPPER`), while keeping plain stable `cargo build` 100% functional by default.

### 3.2 Pretty DTT Term Printer & In-Memory `DttDiagnostic` — Done
- [x] Shared renderer (`pretty.rs`) translating lowered `rustc` types back into clean surface syntax (`TNat::lit!(n)`, `TFin::lit!(i below n)`, `TList::lit![...]`, `TVec::lit![...]`, direct calls `Name<...>`, `Sig::App<...>`, index projections `V::N`) across Phase 2A/2B/3 diagnostics, MCP, and LSP.
- [x] Library-first in-memory `DttDiagnostic` + `DiagSink` (`diag.rs`) and `run_collecting` worker-thread execution (zero subprocess JSON files) + 5 blessed Layer 3 `.stderr` snapshots.

### 3.3 In-Process Analysis Service & MCP Server (`cargo du-t3 mcp --project-dir .`) — Done
- [x] Shared `du_t3_driver::service` library calling `rustc_driver` directly in-process on fresh 16 MB worker threads under `COMPILER_LOCK` (cached dependency context + per-edit crate recompilation + in-memory `FileLoader` overlays — zero subprocess JSON IPC).
- [x] Official `rmcp` server exposing **10 tools** (`list_program`, `check_fast`, `cargo_check_full`, `get_holes`, `eval`, `check_eq`, `suggest_arms`, `inspect_goal`, `show_definition`, `fill_hole`), verified by Layer 4 duplex + `TokioChildProcess` tests (`crates/du-t3-mcp/tests/mcp.rs`).

### 3.4 LSP Server (`cargo du-t3 lsp`) — Done
- [x] Official `lsp-server` + `lsp-types` server reusing `du_t3_driver::service` directly in-process over stdio (`didOpen`/`didChange`/`didSave`/`didClose`, `publishDiagnostics`, `hover`, `inlayHint`, `codeAction`), verified by Layer 4 `Connection::memory()` + stdio child-process tests (`crates/du-t3-lsp/tests/lsp.rs`).

---

## Phase 4 — Flagship Showcases — Done

End-to-end example crates under `examples/*` (each depending solely on `du-t3`, with zero crate-level `#![allow(...)]`, `compile_fail` doctests, runtime tests, and clean `du-t3-driver` verification):
- [x] **4.1 Shape-checked Tensor / Matrix operations (`examples/tensor`)**: `Size`/`Shape1`/`Shape2` over `TVec<Size>`, stateful `Buffer`/`BufferRef` (`Data` + `AsDynTrait`), `ContiguousTensor` with `IsDefEq`-checked zero-copy `reshape`, `matmul`, and `transpose`.
- [x] **4.2 Credit-/phase-indexed Protocol Handle (`examples/protocol`)**: two-index ATB `State: <P: Phase, Credits: TNat> -> Type`, lifetime-scoped stateful `Transport<'a, S>` (`Data` + `AsDynTrait<'a, S>`), and credit-consuming typestate `Conn<'a, S>`.
- [x] **4.3 Stack-depth-verified Bytecode Compiler (`examples/bytecode`)**: ATB-indexed `Instr: <In: TNat, Out: TNat> -> Type` with dependent `Seq<A, B: Instr::Value<In = A::Out>>`, stateful `Executable<Code>`, and depth-verified runtime stack VM.
- [x] **4.4 Schema-driven Storage Registry (`examples/registry`)**: `ColKind` + stateful `ColSpec` (`Data` + `AsDynTrait`), schema `zfn`s over `TVec<ColSpec::AsType, N>` (`RowWidth`, `NullableCount`), and `TableRegistry<S>` with `TFin`-indexed column access and heterogeneous `&dyn ColumnView::AsDynTrait` storage.

---

## Phase 5 — MLTT + NbE Semantics Overhaul — Done

The blessed semantics overhaul specified in [`semantics_overhaul.md`](semantics_overhaul.md): replace the old `{formation, intro, elim, conv}` / `AsTrait` / `TypeCheck` / `AssertEq` ABI with a **Martin-Löf type theory + normalization-by-evaluation** kernel where `rustc`'s trait solver performs every check. Marked done per the §9 mainline promotion sequence:

- [x] **Locked 2-tier kernel** in `crates/du-t3-core`: the 7 judgement traits (`Expr`, `HasEval` + `Eval<X>`, `IsDefEq`, `Type`, `InferType`, `NormalForm`, `OfType`) + sealed `Dtt::Evaluator` / `Dtt::CanCompute` / `Dtt::ComputeBlockLayer` / `Dtt::PiApplyWhere`, uniform `Unit` / `Void`, and the self-hosted `Dtt` meta-domain.
- [x] **27 `Dtt::*` marker supertraits + 31 `Dtt::ExprKind` constructors** (`Match`, `PiMotiveStep`, `PiMotiveLam`, `PiAdapter`, `PiLambda`, `Hole`, ...), 8 `IsHoleEnclosingKind` impls; the two-color (`Expr` | `Value`) axiom with the 4-mode bound translator and `flip_value_eq` index equalities.
- [x] **Recursor-first recursion**: `RecStrategy::{None, PureIh, PiMotive, BelowBRec}` classification (`Direct` deleted), Lean-exact `below` / `BRecOn` / `BRecMatcher` / `BRecStep` course-of-values modules, and the `Dtt::BelowLookup` `E0277` non-structural-recursion trap.
- [x] **Topological-frontier `_Let_d: Dtt::ComputeBlockLayer` compute blocks** (index-transparent `let` bounds; the 37-`let` `MulAddBits` diamond collapses to 10 frontier traits).
- [x] **`#10` Pi types**: `decl zfn Name { TArgs } [: <Indices>] <IArgs> -> Ret;` + `impl zfn Sig { TArg = Expr, ... } for Target;` attachments with `__Arg_k` / `__ApplyWhere` cross-crate carriers, `TFn::Lambda` / `TFn::App`, and `RecStrategy::PiMotive`; kind-tagged `[pub] use zfn|ctor|zenum|zstruct|(decl zfn)` imports.
- [x] **Named `?name` holes** capturing `IH_*` inside `Arm*__CanCall`, with the deep-embedded 7-file hole engine.
- [x] **Promotion sequence (dependency order, per `semantics_overhaul.md` §9)**:
  1. [x] Promote `du-t3-core`, `du-t3-macros`, `du-t3`, `du-t3-corpus` from `semantics_probes/probe-27` into mainline `crates/` (adding Pi UI fixtures + `pass/{attachments,pi_types,index_shenanigans,mul_add_bits}.rs`; every `.rs` file < 1000 LoC; 72-fixture UI suite).
  2. [x] Port flagship showcases (`examples/{tensor,protocol,bytecode,registry}`) to `::Value` / `OfType` / direct calls / kind-tagged `use` / `decl zfn` & `impl zfn`.
  3. [x] Sync `du-t3-driver`, `du-t3-lsp`, `du-t3-mcp`, `cargo-du-t3` to the 27 `Dtt::*` markers & 31 `Dtt::ExprKind`s (closed-world for `Block`/`Match`/`PiMotiveStep`/`PiMotiveLam`, hole-cascade suppression for `Dtt::CanCompute`, re-blessed `.stderr` snapshots, Lee–Jones–Ben-Amram Size-Change Termination for kept self-calls and mutual-recursion cycles).
  4. [x] Refresh docs (`AGENTS.md`, `README.md`, `docs/`) and run all 5 workspace verification gates (`--no-default-features`, `--workspace`, `-Znext-solver`, `RUSTDOCFLAGS="-D warnings" cargo doc`, and `--features driver`).

---

## Phase 6 — Productization, Multi-Version `compat/` Matrix & Distribution

Make `du-t3` turnkey for both Nix and non-Nix Rust developers and effortless to wire into Claude Code, OpenCode, and editors.

### 6.1 Crates.io Publication (100% Stable Library DAG) — Metadata Ready
- [x] Dual `MIT OR Apache-2.0` license files (`LICENSE-MIT`, `LICENSE-APACHE`), `[workspace.package]` publishing metadata (`license`, `keywords`, `categories`), crate-level descriptions, and `.github/workflows/ci.yml` 5-check CI pipeline.
- [ ] Verify with `cargo package --list` and `cargo publish --dry-run` (keeping `du-t3-corpus` as `publish = false`), and publish bottom-up: `du-t3-core` → `du-t3-macros` & `du-t3-builtins` → `du-t3` → `du-t3-driver`.

### 6.2 Multi-Version `rustc_private` Compatibility Matrix (`compat/`)
- [ ] Refactor `crates/du-t3-driver/src/compat.rs` into range-based version backends (`compat/mod.rs` + `compat/rustc_<start>_<end>.rs`) selected by `build.rs` via `rustc -vV` `(major, minor)` cfgs.
- [ ] Keep 100% of `rustc_private` version churn quarantined behind the fixed `compat` facade so adding support for a new 6-week Rust release is a deterministic PR validated against Layer 3 & Layer 4 suites.
- [ ] Teach `cargo-du-t3` (when invoked in `RUSTC_WORKSPACE_WRAPPER` mode) to verify active `rustc -vV` against `BUILT_RUSTC_VERSION` and print an actionable one-line install hint on mismatch.

### 6.3 Single-Binary `cargo-du-t3`, Typed Holes, Docs Remake & Distribution
- [x] **Unified judgement ABI & `Dtt::ExprKind`**: replaced `AssertEq`/`MetaKind`/`__DTT_META` with the `HasEval` / `IsDefEq` / `OfType` kernel (17 constructors at the time; since extended to 31 by the MLTT + NbE overhaul — see Phase 5), ad-hoc Pi attachments (since re-spelled `impl zfn Sig { ... } for Target;`), and `du-t3-driver`'s deep-embedded zero-`String` `Program<'tcx>` + real `tcx`-level `checks/def_eq.rs`.
- [x] **Collapse to ONE executable (`cargo-du-t3`)**: removed separate `du-t3-driver` and `du-t3-driver-impl` binaries; `cargo-du-t3` self-dispatches as `RUSTC_WORKSPACE_WRAPPER` (passing non-`du-t3` crates directly to `rustc` via `exec`, injecting `RUSTDOCFLAGS` for `test`/`doc`, and running `du_t3_driver::run` in-process for `du-t3` crates).
- [x] **Named `?name` typed holes & interactive refinement**: `<zfn>::holes::<name>::Hole<Caps...>` + 7-file deep-embedded `holes/` engine (direct + indirect backwards inference, solver-based meet-semilattice, GADT-filtered suggestions), speculative `fill-hole` (CLI + MCP + LSP quick-fixes), `show-definition`, and full-block `eval`.
- [x] **`cargo du-t3 init`, `doctor`, direct `--json` CLI queries & 10-tool MCP**: idempotent setup with opt-in `--with-mcp` (`.mcp.json`) and `--with-skill` (tracked `crates/cargo-du-t3/assets/SKILL.md`), `doctor` preflight, `--json` CLI queries (`check --json`, `holes`, `fill-hole`, `show-definition`, `list`, `eval`, `check-eq`, `suggest-arms`, `inspect-goal`), and the 10-tool `rmcp` MCP server + UTF-16 LSP.
- [x] **5-directory documentation remake (`docs/01-getting-started/` .. `docs/05-internals/`) + root `README.md` + `mdBook`** (`book.toml` + `docs/SUMMARY.md`), replacing superseded flat `DESIGN.md`, `DIAGNOSTICS.md`, and `docs/*.md`.
- [ ] **Non-Nix distribution**: GitHub Actions release matrix building precompiled tarballs across Linux/macOS targets and recent stable `rustc` versions, wired to `[package.metadata.binstall]`.
- [ ] **Nix users**: Repo-root `flake.nix` pinning exact `rustc` + `rustc-dev` + `rust-src` + glibc rpath (`packages.default` + `devShells.default`).

---

## Phase 7 — `const` Generics, `TStr` & `_T` Literal Suffix Sugar

Make compile-time strings, chars, and numeric literals feel completely native inside `du_t3::program!`.

- **First-class `const` generic parameters** (`const C: char`, `const N: usize`, etc.) across `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl`, and `du-t3-driver` (validated in `semantics_probes/` first).
- **`du_t3::std::TStr`** (`Nil`, `Cons<const CHAR: char, Tail: TStr::Value>`): compile-time strings with `TStr::lit!("abc")`, `Eq`, `Concat`, `Length`, and `Reify` to runtime `&'static str` / `&'static [char]`.
- **`_T` literal suffix rewriting inside `du_t3::program!`**:
  - `2_T` → `::du_t3::std::TNat::lit!(2)` (integer literals)
  - `"abc"_T` → `::du_t3::std::TStr::lit!("abc")` (string literals)
  - `'a'_T`, `true_T`, `false_T` (char / bool literals)
  - Plus `pretty.rs` folding `TNat` / `TStr` back into `2_T` / `"abc"_T` (or `lit!`) in diagnostics, MCP, and LSP.

---

## Open Design Explorations (Future / Next Canvas)
- **Automatic attachment inference**: today every Pi attachment is spelled explicitly (`impl zfn Sig { ... } for Target;`); explore deriving compatible attachments automatically from a `zfn`'s parameter/return structure where rustc's solver can prove them, keeping the explicit form as the escape hatch.
- **Inline lambdas with captures & returning lambdas inside `zfn` bodies**:
  - Inline closure expressions inside `zfn` impls (lambda-lifted as nested capture modules with explicit captured argument bundles, e.g. passing an inline lambda directly to `TList::Map` without naming a top-level `impl zfn TFn { ... } for ...;` attachment).
  - Returning first-class lambdas / curried functions from `zfn`s — both named Pi returns (`zfn Adder<N: TNat::Value>: NatEndo::Value`) and potentially anonymous Pi return syntax (`zfn Adder<N: TNat::Value>: <M: TNat::Value> -> TNat::Value`).
- **`#[zderive(...)]` ABI**: module-attached `Dom::zderive!(@zenum ... / @zstruct ...)` macro protocol so domains like `BEq` or `Reify` can implement derives directly inside `impl BEq { pub macro_rules! zderive { ... } }`.
- **Higher-order function ergonomics**: specialized attachment sugar or macro-generated mappers (`TList::define_map!`) alongside `TFn`.

---

## Testing Strategy

A layered test architecture where each layer can be run and debugged independently:

1. **Layer 1 — Kernel & Proc-Macro Tests (`crates/du-t3-core`, `crates/du-t3-macros`, `crates/du-t3`)** — *100% stable Rust, runs in `cargo test`*:
   - Compile-time kernel invariants and negative teeth in `crates/du-t3-core/src/teeth.rs`.
   - Thin `du-t3-macros` doctests covering empty invocations, smoke expansion, and parser `compile_fail` diagnostics; `du-t3` facade doctests (with and without `std`).
2. **Layer 2 — Type-Level Pass/Fail Corpus (`crates/du-t3-corpus`) and Standard Library Suite (`crates/du-t3/tests/std_*.rs`)** — *100% stable Rust, runs in `cargo test`*:
   - **Passing corpus** (`src/lib.rs` + `tests/pass/*.rs`): end-to-end `du_t3::program!` domains, functions, indexed GADTs, `zstruct` runtime methods / `AsDynTrait`, kind-tagged imports, `impl zfn` attachments (`pi_types`, `attachments`), `below`-recursion stress (`mul_add_bits`), and index-shenanigans cases.
   - **UI failure suite** (`tests/fail.rs` + `tests/ui/*.rs`, 72 fixtures): compiles every negative fixture against freshly built workspace crates and asserts exact `rustc` error codes and diagnostic substrings.
   - **Standard library suite** (`crates/du-t3/tests/std_{pass,collections_pass,interop_pass,reify_pass}.rs`): every domain, operation, and literal macro of `du_t3::std` checked with `IsDefEq` from a downstream crate, including downstream `du_t3::program!` code that matches on and calls the upstream library domains.
3. **Layer 3 — Driver E2E & Diagnostic Snapshots (`crates/du-t3-driver/tests/driver/*.rs`, `crates/cargo-du-t3/tests/**`)** — *runs under `--features driver`*:
   - In-process `run_collecting` & `run_with_program` tests, single-binary `cargo-du-t3` wrapper/CLI/init/doctor/query tests, showcase driver checks, and 5 blessed `.stderr` snapshots — covering Phase 2A/2B/3 diagnostics, structural termination (recursor-first `PureIh` / `PiMotive` / `BelowBRec` + Lee–Jones–Ben-Amram SCT for kept self-calls), ATB enforcement, typed-hole stress tests, and passthrough on non-`du-t3` crates.
4. **Layer 4 — MCP & LSP Integration Tests (`crates/du-t3-lsp/tests/lsp.rs`, `crates/du-t3-mcp/tests/mcp.rs`, `crates/cargo-du-t3/tests/{lsp,mcp}_stdio.rs`)** — *runs under `--features driver`*:
   - **In-process handler tests**: call the underlying analysis service directly against fixture crates to test `list_program`, `check_fast`, `eval`, `check_eq`, hover, inlay hints, and code actions with fast feedback.
   - **Black-box stdio protocol tests**: spawn `cargo du-t3 mcp` (JSON-RPC over `TokioChildProcess`) and `cargo du-t3 lsp` (`Content-Length:` framed JSON-RPC: `initialize` → `didOpen` → `hover` / `codeAction` / `publishDiagnostics` → `shutdown`) over piped `stdin`/`stdout` and verify exact wire responses.