# Driver & Interactive Tooling (`cargo-du-t3`)

Plain stable `rustc` is already a sound kernel — **but** raw trait-solver errors can expose lowered `_match_k` / `Arm*__CanCall` / `__NF` machinery, and plain `rustc` has no built-in termination checker or interactive typed-hole assistant.

**`crates/cargo-du-t3`** (shipping as the single unified **`cargo-du-t3`** binary — driver verifier, typed-hole engine, `WorkspaceService`, LSP server, 13-tool MCP server, and Cargo wrapper, targeting Linux and macOS) sits cleanly above `rustc`:

1. Preempts raw `rustc` noise via proactive Phase 1 / 2A / 2B checks inside `rustc_driver::Callbacks::after_expansion`.
2. Enforces totality (recursor-first by construction + Lee–Jones–Ben-Amram SCT for kept self-calls and mutual cycles) and closed-world invariants.
3. Powers CLI queries, named `?name` typed holes (`list-holes` / `inspect-hole` / `fill-holes`), LSP, and the 13-tool MCP server **entirely in-process** with zero subprocess IPC and zero temp files.

---

## 1. Execution Phases

```mermaid
flowchart TD
    hook["<code>rustc_driver::Callbacks::after_expansion</code>"]
    p1["Phase 1: <code>program/</code><br/>KernelDefs (7 judgements + <code>Dtt::Evaluator</code> + 26 markers + <code>Dtt::Expr</code><br/>+ <code>BelowPairProj</code>/<code>BelowLookup</code> + 30 <code>ExprKind</code> tags)<br/>→ <code>Program&lt;'tcx&gt;</code> + <code>StdDefs</code>"]
    holes["<code>holes/</code> (7 modules)<br/>Deep-embedded <code>HoleInfo&lt;'tcx&gt;</code> on <code>Program&lt;'tcx&gt;.holes</code>"]
    p2a["Phase 2A: Structural &amp; Totality Checks<br/><code>exhaustiveness</code> · <code>arm_bounds</code> · <code>struct_lits</code> · <code>closed_world</code> · <code>termination</code> (SCT)"]
    gate{"Structural<br/>error-free?"}
    p2b["Phase 2B: Targeted Solver Checks<br/><code>solver.rs</code> + <code>solver_crawl.rs</code> + <code>def_eq.rs</code> + <code>value_param_eq.rs</code><br/>skips only hole-tainted obligations"]
    hem["<code>holes::check_with_views</code><br/>emits <code>[dtt] typed hole</code> diagnostics with full <code>HoleInfoView</code>"]
    p3["<code>rustc</code> Trait Solver + Buffered Output<br/>Phase 2 emits clean <code>[dtt]</code> diagnostics; resolution-time seal errors filtered by span"]

    hook --> p1
    p1 --> holes
    holes --> p2a
    p2a --> gate
    gate -- "Yes" --> p2b
    gate -- "No" --> hem
    p2b --> hem
    hem --> p3
```

---

## 2. Phase 1: Deep-Embedded `Program<'tcx>` IR (`program/`)

Phase 1 transforms `TyCtxt<'tcx>` into an eagerly collected, cross-linked compiler IR (`Program<'tcx>`) with **zero string-based discovery**, in a single pass over `tcx.all_impls(du_t3_core::Expr)`. Every entity is indexed strictly by `DefId`s, `Symbol`s, `Ty<'tcx>`, and strongly typed IDs — obtained exclusively from `rustc`'s trait system (`Dtt::ExprKind` + the 26 global `Dtt::*` markers + kernel `Dtt::Expr`), **never** by string-matching item, trait, or module names.

```mermaid
flowchart LR
    k["<code>collect/kernel.rs</code><br/><code>KernelDefs</code> (strictly <code>du_t3_core</code>)<br/>+ <code>StdDefs</code> (<code>du_t3::std</code>)"]
    t["Trait Layer: <code>collect/traits.rs</code><br/><code>GlobalTraitCollect</code> → 20 typed maps +<br/><code>can_computes_by_mod</code> on <code>GlobalTraits</code>"]
    e["Expr Layer: <code>expr_kind.rs</code> + <code>expr_decode.rs</code><br/>30 typed <code>*Expr</code> structs + 8-variant<br/><code>HoleEnclosingExpr</code> → deep-embedded <code>ExprKind&lt;'tcx&gt;</code>"]
    d["Entity Layer: <code>collect/{mod,domains,funcs,indexes,match_detect,scrutinees,taint}.rs</code><br/><code>DriverCollect&lt;'tcx&gt;</code> → 9 typed maps + <code>abi_errors</code>"]
    p["<code>Program&lt;'tcx&gt;</code><br/>Typed IDs + 30 reverse <code>DefId</code> tables + <code>holes/</code>"]

    k --> t
    k --> e
    t --> d
    e --> d
    d --> p
```

| Layer / Step | Module(s) | Key Types & Responsibility |
|---|---|---|
| **Kernel & Std bootstrap** | `collect/kernel.rs` | `discover_kernel` locates **`du_t3_core` strictly** (no fallback to `du_t3`; linking `du_t3` without the kernel is a hard `[dtt]` error) and populates `KernelDefs`: the 7 judgement traits (`Expr`/`__DttExprKind`, `HasEval`/`__NF`, `Normalizes`, `IsDefEq`, `Type`, `InferType`/`Type`, `OfType`), `Dtt::Evaluator`, `Dtt::CanCompute`, all **26 global `Dtt::*` markers**, `Dtt::BelowPairProj` (+ `Fst`), `Dtt::BelowLookup`, and all **30 `Dtt::ExprKind` tags**. `discover_std_defs` resolves canonical `du_t3::std` `StdDefs` (`TNat`, `TFin`, `TList`, `TVec`) so literal folding in `pretty.rs` never mis-folds user domains. |
| **Trait layer** | `collect/traits.rs` | `GlobalTraitCollect` scans `compat::all_traits_in_crate_graph(tcx)` once and classifies subtraits via `compat::explicit_supertrait_def_ids` into **20 typed maps** on `GlobalTraits` (`intros`, `canonicals` [historical field for `Dtt::Value`], `terms`, `values` [historical field for `Dtt::Expr`], `small_motives`, `large_motives`, `small_matchers`, `large_matchers`, `small_elims`, `large_elims`, `larger_types`, `large_infers`, `interfaces`, `pi_interfaces`, `compute_blocks`, `match_inputs`, `arm_checks`, `return_checks`, `below_motive_families`, `brec_steps`) plus `can_computes_by_mod` (enclosing module → `Dtt::CanCompute`/`ComputeBlockLayer`/`PiApplyWhere`; `Dtt::PiArg` via `KernelDefs`). Missing mandatory items produce `Err(AbiError)`. |
| **Expr layer** | `expr_kind.rs`,<br/>`expr_decode.rs` | All **30 typed `*Expr` structs** mirror exact kernel bounds (`IsDomainKind`, `IsMotiveKind<Dom>`, `IsMatcherKind<Dom, M>`, `MatchArm<Dom, M, Matcher<Dom, M>>`, `Block<Fn>`, `Match<Fn>`, `PiMotiveStep<Dom, M, Of>`, `PiMotiveLam<Sig, Fn>`, `Hole<Fn>` — no untyped `Ty<'tcx>` child fields), decoded into `ExprKind<'tcx>` with zero trait-solver fallback. The closed **8-variant `HoleEnclosingExpr<'tcx>`** mirrors `IsHoleEnclosingKind`: `ZfnApp`, `MatchArm`, `PiMotiveStep`, `Matcher`, `BRecStepImpl`, `Block`, `Match`, `StructCarrier`. |
| **Entity layer** | `collect/{mod,domains,funcs,indexes,scrutinees,taint}.rs` | **9 typed `DriverCollect<'tcx>` maps** index `ZenumId`, `ZstructId`, `DeclZfnId`, `ZfnId`, `MatchId`, `BlockId`, `StructLitId`, `AttachmentId`, and `HoleId`. `collect/domains.rs` runs `require_pi_domain_traits` + `require_pi_interface` for every `decl zfn` (verifying `intro::Intro`, `Value`, `Term`, `Expr`, `intro::Interface`) and populates `brec_matcher_to_zenum` / `brec_step_to_zenum` reverse indexes on `Program` for recursive `zenum`s. |
| **`MatchKind` recovery** | `collect/match_detect.rs` | `detect_top_match` inspects a standalone `zfn`'s `eval_impl` `type __NF` and its `Dtt::Evaluator` `__CanCall` impls (`can_computes_by_mod`), then peels eliminator wrappers via `unwrap_elim_projection` (`Eval<X>` / `HasEval::__NF`, `__LocalEval`, `LargeInfer::__DttUnwrap`, and `Dtt::BelowPairProj::Fst` in a bounded 8-deep loop) to recover `_match_0` and its `MatchKind` (`Small`, `SmallBelow`, `Large`, `LargeBelow`) across all strategies including `RecStrategy::PiMotive`. |
| **Meta-domain filtering** | `program/mod.rs` | `Dtt::ExprKind` stays in `prog.zenums` and `prog.gate_to_domain` so sealing/eliminator checks cover it too; `Program::is_kernel_meta_domain` hides it from user-facing `list_program`, `suggest_arms`, and hole suggestions. |

---

## 3. Phase 2A & 2B Verification Checks (`checks/`)

`checks::run_all_with_views(tcx, prog, sink, views)` first emits any Phase 1 `prog.abi_errors` (`MalformedDomain`), then runs the 5 Phase 2A structural passes unconditionally; when those produce no errors, Phase 2B runs `sites.rs`, `solver.rs` (+ `solver_crawl.rs` / `solver_return.rs`), and `def_eq.rs`; finally `holes::check_with_views` and `value_param_eq::check` run. `run_all_for_fill` runs the same structural, site/solver/def-eq, and `value_param_eq` passes without emitting hole diagnostics so `fill_holes` can validate fills even while other functions still contain holes. Phase 2B skips only obligations whose expression carriers contain a hole or transitively reference a hole-tainted `zfn` (`Program::hole_dependent_defs`, computed by `collect/taint.rs`), so a `?hole` in one function can never hide a real `solver`/`def_eq` error in another:

| Pass | Phase | Responsibility |
|---|---|---|
| `exhaustiveness.rs` | 2A (Check 1) | Iterates `Program::local_matches` directly so every `_match_k` (top-level, body-level expression match, or nested match) is checked exactly once: missing arms (`MissingMatchArm` + paste-ready `ctor_skeleton`), duplicate arms (`DuplicateMatchArm`), wrong domain ctor (`WrongArmConstructor`), missing GADT ATB index bindings (`MissingAtb`) |
| `arm_bounds.rs` | 2A (Check 2) | Constructor validity, arity, and strict match-arm field bounds (`ArmBoundMismatch`); permits only exact declared constructor bounds (instantiated at the pattern args) and the principled `OfType<Dom::AsType<...>>` narrowing; closes the partial-arm gap and preempts `E0271`/`E0284` |
| `struct_lits.rs` | 2A (Check 3) | Verifies every required (non-defaulted) `type`/`const`/`fn` on `Dom::Interface` is present in `_struct_k::Carrier` (`IncompleteStructLiteral`) |
| `closed_world.rs` | 2A (Check 4) | Closed-world audit over all 30 expression kinds: rejects any `impl InferType` (local or upstream) targeting a domain `AsType<...>` whose `Self` is neither a canonical introduction (`Ctor`, `Data`, `Lambda`) nor a compiler-emitted carrier (`ZfnApp`, `PiApp`, `Block`, `Match`, `MatchArm`, `PiMotiveStep`, `PiMotiveLam`, or field projection); rejects any local impl of `formation::Gate` / `seal::Sealed` on a non-canonical type (`ClosedWorldViolation`); detects seal-privacy leaks via `DefId` and reports their spans for buffered-output filtering (`SealPrivacy`) |
| `termination.rs` | 2A (Check 5) | Structural termination over the unified call graph of local `zfn`, `_match_k`, `_block_k`, and `_struct_k` modules (details below) |
| `sites.rs` | 2B | External DTT site and Pi-attachment validation: walks local user HIR outside generated modules, lowers concrete types via `compat::lower_hir_ty`, validates concrete `zfn`/constructor/`PiApp` applications against declared signature predicates using `DefId` tables and rustc's solver, catches impossible `=> !` arm evaluations, and validates local `impl zfn` attachment return types and domain index equations with surface-only diagnostics |
| `solver.rs` + `solver_crawl.rs` + `solver_return.rs` | 2B (Checks 6–9) | Targeted `InfCx` / `check_predicate` queries + recursive proof-tree crawling, inner-before-outer: `ComputeBlock` `let` bindings on `_Let_d` / `Block__CanCall` associated types (`LetBoundMismatch`, preempts `E0275` on recursive callees), expression scrutinees (`ScrutineeTypeMismatch`), `zstruct` literal field RHSs (`StructFieldTypeMismatch`), and `zfn` arm / direct-body return RHSs on `_ReturnCheck` / `ArmCheck` (`ReturnTypeMismatch`), including return-index ATB checks (`solver_return.rs`) that report found vs expected indices without lowered projections. Obligations referencing a hole-tainted carrier (`Program::ty_contains_hole`) are skipped |
| `def_eq.rs` | 2B | Real `tcx`-level `IsDefEq`: inspects local `fn` / `const` bodies (via HIR + `compat::lower_hir_ty`, without body `typeck` diagnostics or `.long-type-*.txt` dumps), local item explicit predicates, and concrete local ADT predicates for `L: IsDefEq<R>` obligations on free functions, trait assoc fns, and inherent assoc fns; normalizes both sides through `du_t3_core::HasEval::__NF` in `tcx`, compares the resulting `Ty<'tcx>` values, and emits `AssertEqMismatch` with pretty `expected` vs `found` terms. Pairs touching hole-tainted carriers are skipped |
| `holes.rs` | Post-2B emission | Emits `DiagKind::TypedHole` at each `?name` span with full `HoleInfoView` (`site`, `context`, `goal`, `suggestions`); runs after Phase 2B so hole diagnostics never suppress real solver/def-eq checks |
| `value_param_eq.rs` | Post-2B | Detects direct `D: IsDefEq<Rhs>` bounds on `Value`-typed runtime parameters (using `canonical_to_domain` + `KernelDefs::is_def_eq`, deduplicated across multi-method `impl`s) and emits `DiagKind::ValueParamDefEq` (LSP code `value_param_def_eq`) preempting rustc's confusing `E0284` |

### `termination.rs` — Recursor-First + SCT

Recursor-first functions emit **zero self-calls** and terminate trivially by construction: `PureIh` under `MatchKind::Large` (rewritten to `IH::__DttUnwrap`), `PiMotive` (rewritten to `_pi_motive::App`), and destructured `BelowBRec` under `MatchKind::LargeBelow` / `SmallBelow` (rewritten to `BelowPairProj` / `BelowLookup` projections). Kept self-calls — `PureIh` under `MatchKind::Small`, undestructured `SmallBelow` `BelowBRec`, direct bodies, and mutual-recursion cycles — are verified via full Lee–Jones–Ben-Amram Size-Change Termination closure over both RHS type trees:

- **Carrier following**: the analysis expands `__LocalEval` projections and follows nested `_match_k::Match` (`ExprKind::Match`), `_block_k::Block`, and `_struct_k::Carrier` carrier ADTs plus eliminator projections (`brec_matcher_to_zenum` marks `BRecMatcher` nodes), so size relations propagate through the whole lowered call graph.
- **HIR direct supertraits for mutual `__CanCall` cycles**: mutually recursive computation traits (`Ping <-> Pong` arm-bundle cycles) would make rustc's supertrait queries diverge with a fatal `E0391` before SCT ever runs. `compat::explicit_supertrait_def_ids` therefore reads resolved `GenericBound::Trait` paths **directly from HIR** for local traits (falling back to `explicit_super_clauses_of` upstream), so cycle detection never touches the live query stack.
- Edges through unfinished `?name` holes are skipped (the hole is the obligation); cycles without a strictly decreasing structural parameter emit `NonTermination` with a `cycle: Ping -> Pong -> Ping` trace.

---

## 4. Named `?name` Typed-Hole Engine (`holes/`)

The 7-file `holes/` engine runs in Phase 1 and stores pure `'tcx` `HoleInfo<'tcx>` entries directly on `Program<'tcx>.holes`:

```mermaid
flowchart LR
    expr["<code>Dtt::ExprKind::Hole</code><br/><code>&lt;super::super::AsTerm, Enclosing&gt;</code>"]
    site["<code>site.rs</code><br/>O(1) resolution from the 8-variant<br/><code>HoleEnclosingExpr</code> → 7 <code>HoleSite</code> kinds"]
    ctx["<code>context.rs</code><br/>in-scope bindings &amp; bounds"]
    infer["<code>infer.rs</code><br/>backwards obligation walk<br/>(<code>Eval&lt;Hole&gt;</code> unwrapping)"]
    lat["<code>lattice.rs</code><br/><code>rustc</code>-solver meet-semilattice<br/>+ <code>Dtt::CanCompute</code> cascade suppression"]
    sug["<code>suggest.rs</code><br/><code>in_scope</code> · GADT ctors · <code>zfns</code>"]
    view["<code>view.rs</code> + <code>pretty.rs</code><br/>serializable <code>HoleInfoView</code>"]

    expr --> site --> infer --> lat --> sug --> view
    expr --> ctx --> infer
    ctx --> sug
    lat --> view
    site --> view
    ctx --> view
```

1. **`site.rs`**: resolves the `HoleSite` in O(1) directly from `HoleExpr::enclosing`'s 8-variant `HoleEnclosingExpr` (`ZfnApp`, `MatchArm`, `PiMotiveStep`, `Matcher`, `BRecStepImpl`, `Block`, `Match`, `StructCarrier`) into the 7 structural `HoleSite` kinds: `zfn_body` (`_ReturnCheck` / `HasEval` impl), `match_arm` (`ArmCheck` / `Arm*__CanCall` impl), `match_scrutinee`, `let_rhs` (`_Let_d` / `Block__CanCall` assoc), `block_tail` (`__Dtt_Block_Out`), `struct_field` (`Interface` impl), and `struct_type_arg` (`Dom::Data<..., Carrier>` slot).
2. **`context.rs`**: collects ambient lifetimes and type parameters in declaration order from the enclosing impl (`_ReturnCheck`, `ArmCheck`, `Step_*__CanCall`, `Block__CanCall` / `_Let_d`, or `Interface`) and `explicit_predicates_of`, remapping clauses into the hole's capture scope and reducing each binding's bounds via `lattice.rs`.
3. **`infer.rs`**: walks obligations backwards from the enclosing return/field/`let` bound through constructors (`unique_impl_obligations`) and `zfn`/Pi calls into **direct** obligations on `?name` plus **indirect** super-expression obligations. **`Eval<Hole>` unwrapping**: obligations phrased as `HasEval`/`__NF` projections around the hole (e.g. `Eval<Hole>: ...` produced by the `Expr`→`Value` bridge) are peeled via `kernel.nf_assoc` projections back to the bare `Hole` type, so the goal reports the hole itself rather than an opaque projection.
4. **`lattice.rs`**: uses `rustc`'s own trait solver (`compat::predicate_must_hold` in `elaborated_param_env`) to reduce redundant supertraits to maximal elements only (≤64 bindings, quadratic entailment matrix). **`Dtt::CanCompute` cascade suppression**: `is_internal_supertrait` filters every elaborated kernel/ABI supertrait — `Sized`/`MetaSized`/`PointeeSized`, `Expr`, `HasEval`, `Normalizes`, `InferType`, all 26 global `Dtt::*` markers (including `Dtt::CanCompute`, `ComputeBlockLayer`, `PiApplyWhere`), and domain `Gate`/`Intro`/`Elim`/`Motive`/`Matcher`/`LargerType`/`LargeInfer` traits — out of surface hole bounds, so `__CanCall` computation cascades never pollute the reported goal.
5. **`suggest.rs`**: queries `rustc`'s solver for `in_scope` matches, **GADT-filtered** constructors (plus `zstruct` inline skeletons and compatible attached `decl zfn` lambdas), and matching `zfn` templates.
6. **`view.rs`**: projects `HoleInfo<'tcx>` through `pretty.rs` into the `rustc_private`-free `HoleInfoView`.

---

## 5. `DefId`-Driven Pretty Printer (`pretty.rs`), `diag.rs` & Buffered Output (`output.rs`)

### `pretty.rs`

Translates `Ty<'tcx>` and `TraitRef<'tcx>` back into surface `du_t3::program!` syntax strictly via `Program<'tcx>` `DefId` tables, `ExprKind`, and `StdDefs` (zero string-based analysis, zero fallbacks):

- Canonical `du_t3::std` `TNat`, `TFin`, `TList`, `TVec` chains fold into `TNat::lit!(n)`, `TFin::lit!(i below n)`, `TList::lit![T; ...]`, `TVec::lit![T; ...]`.
- `<Fn<...> as HasEval>::__NF` projections (matched by `KernelDefs::nf_assoc` + `ExprKind::ZfnApp` / `PiApp`) — the normal-form output of every `__CanCall` impl — fold back into `Fn<...>`.
- `<V as Dom::intro::Intro<...>>::Idx` projections fold into `V::Idx`; `ComputeBlock` / `_Let_d` `let`-binding projections fold into their local binding name; `_match_k::Input` projections fold into their surface parameter name (`__Self` → `Self`); `ExprKind::Hole` renders as `?name`.
- `clean_def_path` strips `{formation, intro, elim::small, elim::large, elim, conv}` so paths print as `Dom::AsType` and `Dom::Ctor`.

### `diag.rs` & `output.rs`

- `diag.rs` defines the `rustc_private`-free wire model (**20 `DiagKind` variants** + in-memory `DiagSink`), serialized directly by MCP/LSP.
- Every DTT diagnostic is produced by Phase 2A/2B checks using `TyCtxt`, `Program<'tcx>`, `Dtt::ExprKind`, `Dtt::*` markers, `DefId` tables, and rustc's solver — never by substring-matching rustc diagnostic text.
- `output.rs` installs a buffered emitter (`BufferedEmitter`) in both `DttCallbacks` and `QueryCallbacks` wrapping `AnnotateSnippetEmitter` (or `make_capturing_snippet_emitter` during `WorkspaceService` queries): `with_incidental_suppressed` mutes incidental non-`[dtt]` diagnostics while Phase 2 probes malformed definitions; pre-analysis diagnostics are buffered until `after_expansion`, where callbacks filter any resolution-time diagnostics whose primary span falls inside a `closed_world::seal_privacy_spans` impl span (emitting clean `SealPrivacy` instead) and flush the rest unchanged. Plain Rust errors pass through untouched.
- Five snapshot files under `crates/cargo-du-t3/tests/snapshots/` lock down exact CLI rendering:
  1. `bad_let_bound_recursive_preemption.stderr` — ``[dtt] let binding `S` in `BadLetRecursive` expects `Mode::Value`, but `Double<N>` has type `Nat::AsType` `` (recursive `let`-bound caught with the pretty domain diff; raw `E0275` overflow **absent**).
  2. `missing_arm_vec.stderr` — ``[dtt] non-exhaustive match on `Vec` in `BadVec`: missing `VNil` `` + paste-ready `VNil<T> => ...` help arm.
  3. `missing_atb_vec.stderr` — paired `E0107` arity error + ``[dtt] match on indexed domain `Vec` ... must explicitly bind index `N` via `N = ...` `` with the `Vec::Value<T, N>` fix-it.
  4. `nonvacuity_wrong_assert_eq.stderr` — ``[dtt] definitional equality failed: expected `List::Cons<...>`, found `List::Cons<...>` `` with the full normalized Peano/List chains and the `the normalized LHS and RHS are not equal` note.
  5. `sct_mutual_cycle.stderr` — two `[dtt] potential non-termination` errors (`Ping`, `Pong`) with `cycle: Ping -> Pong -> Ping` / `cycle: Pong -> Ping -> Pong` traces and the strictly-smaller-subterm help.

---

## 6. Single-Binary `cargo-du-t3`, `WorkspaceService`, LSP & MCP

- **Self-dispatching `cargo-du-t3` (`crates/cargo-du-t3/src/cli/`)**: acts as both user CLI (`check|test|build|clippy|doc|run` wrappers, `check --json` + direct `--json` query commands — `list-holes`, `inspect-hole`, `fill-holes`, `list-program`, `list-domain`, `find-by-type`, `show-definition`, `suggest-arms`, `inspect-goal`, `eval`, `check-eq`, `cargo-verify` — plus `init`, `doctor`, `lsp`, `mcp`) and `RUSTC_WORKSPACE_WRAPPER` (`exec`ing real `rustc` on probes/proc-macros/non-`du-t3` crates and calling `cargo_du_t3::run` in-process with `--cfg du_t3_driver` on `du-t3` crates). Both `run_cargo` and `WorkspaceService` pin `CARGO`/`RUSTC`/`RUSTDOC` to `BUILT_SYSROOT` (`cargo_du_t3::pin_built_toolchain`, isolating `target/du-t3` when the ambient toolchain differs), so user projects stay decoupled from `1.99.1` and `init` never writes `rust-toolchain.toml`.
- **In-process `WorkspaceService` (`crates/cargo-du-t3/src/service/`)**:
  - `context.rs` + `deps.rs`: resolves Cargo metadata, builds dependencies into an isolated `<target>/du-t3-service` target dir using `BUILT_SYSROOT`, and tracks `manifest_stamp`, `lock_stamp`, workspace dep dirs, and `dep_stamps` for automatic cache invalidation. `deps.rs` streams `cargo check --message-format=json` and stops the nested Cargo the moment every direct dependency artifact — plus the target's `build-script-executed` when it has a `build.rs` — has been observed, forwarding the build script's `cfg` values into `rustc_args`.
  - `domain.rs`, `extract.rs`, `holes.rs`, `span_match.rs`, `types.rs`, `verify.rs`: back `list_domain`/`suggest_arms` (with unloaded-crate `du_t3::setup!();` and available-domain hints), `find_by_type`, `show_definition` (returning upstream `zfn` signatures + `list_domain` redirects when querying non-local functions), hover/inlay extraction, and bounded `cargo_verify`.
  - `process.rs`: every nested Cargo invocation runs in its own Unix process group under a wall-clock deadline (`DU_T3_CARGO_TIMEOUT_SECS`), with concurrent stdout/stderr drains (64 KiB UTF-8-safe tails), a SIGTERM/SIGKILL group-kill watchdog, and guaranteed reaping — a wedged Cargo can never hang the service.
  - `COMPILER_LOCK` + bounded `try_lock_compiler` acquisition (`DU_T3_LOCK_TIMEOUT_SECS`, poisoned-lock recovery, explicit `service busy` errors) + 16 MB worker threads + in-memory `FileLoader` overlays power live unsaved editor buffers, batched `fill-holes` splices, and synthetic query probes.
  - `query/` (`mod.rs`, `analyze.rs`, `probe.rs` — `QueryCallbacks`): runs in `Analyze`, `Check { include_holes }`, `FillAnalyze`, `HoleSpans`, `Eval`, and `CheckEq` modes; returns `Compilation::Continue` from `after_expansion` when no DTT errors or remaining holes are pending (`Analyze`/`Check` with `ok == true`, `FillAnalyze` with `crate_ok == true`) and finalizes `ok`/`rustc_errors` in **`after_analysis`**, capturing full Fluent-rendered `rustc` errors via `compat::make_capturing_snippet_emitter` into `CheckAnalysis::rustc_errors` / `FillAnalysis::rustc_errors` (so hole-free `check` and crate-completing `fill_holes` runs catch plain Rust `E0308`/`E0311` errors too, while partial-hole `fill_holes` validates all DTT Phase 2A/2B checks). `eval` and `check_eq` query probes emit `use crate as <crate_name>;` so both `crate::...` and `<crate_name>::...` imports work cleanly.
  - `source.rs`: exact doc-comment + balanced-body extraction (`show_definition`) and exact span byte-splicing for batch `fill_holes` (validating duplicate/overlapping targets, splicing all replacements in one overlay, writing modified files atomically only when `apply == true && typechecks == true`).
- **LSP (`crates/cargo-du-t3/src/lsp/`)**: built on `lsp-server` + `lsp-types` over stdio with UTF-16 ↔ char column conversion (`publishDiagnostics`, `hover`, `inlayHint`, `codeAction`).
- **MCP (`crates/cargo-du-t3/src/mcp/`)**: built on `rmcp` over stdio (`tokio::task::spawn_blocking` → `WorkspaceService`) exposing all 13 DTT tools (`check`, `list_holes`, `inspect_hole`, `fill_holes`, `list_program`, `list_domain`, `find_by_type`, `show_definition`, `suggest_arms`, `inspect_goal`, `eval`, `check_eq`, `cargo_verify`) under the server name `du_t3_mcp`, every tool wrapped in a wall-clock deadline (`DU_T3_MCP_TIMEOUT_SECS` for the fast in-process tools, `DU_T3_CARGO_CHECK_TIMEOUT_SECS` + 5s margin for `cargo_verify`).