# TODOs

- [x] Trim `match <scrut> as <Dom::AsTrait<...>>` so `as <...>` is optional when
  `<scrut>` is an in-scope variable whose type is already known in `ambient`
  (done in Phase 1.1: `zfn` parameters, match-arm pattern bindings, and `let`
  bindings; `du-t3-driver` still requires the explicit `as Dom::AsTrait<..., Idx = ...>`
  form when an indexed `zenum` variable carries no index binding in scope).
- Infer ATB index bindings for an indexed `zenum` variable that carries no index
  in scope (`V: Vec::AsTrait<T>` → `N = V::N`), which needs the index's declared
  bound and is therefore not syntactically available to `du-t3-macros`.
- Add `:=` definitional-equality syntax (`IsDefEq`), `Eval<L> = R` directional
  unification, kind-tagged `impl zenum`/`impl zstruct`, and regular Rust items
  inside `du_t3::program!`, rewriting pure userspace `Value`-color bounds &
  `where` clauses into the internal ABI obligations `rustc` needs (see
  `semantics_probes/probe-28/NOTES.md` for Probe 28 & Probe 29 R&D findings):
  - ATB keyword index equalities `I: Dom::Value<Idx := X>` (and `Idx: Bound := X`)
    → `I: Dom::Value<__NF: Dom::Canonical<Idx: IsDefEq<X>>>`.
  - Top-level `where` predicates `L := R` → `L: IsDefEq<R>` and `Eval<L> = R` →
    `L: HasEval<__NF = R>` (inference-driving projection unification for
    `matmul`'s `Shape2<R, K>`).
  - Partial-reduction generic kernels (`examples/tensor/src/ops.rs`): synthesize
    `Dtt::Evaluator: <Zfn>__CanCall<...>` from pure `Value`-color `where`
    predicates whose subject is a registered `zfn` (`DomainIndexTable::is_zfn`,
    same-block or `use zfn`).
  - Postponed follow-ups after initial `fn`/`impl` support: (1) top-level
    regular Rust `struct`/`enum`/`trait`/`type`/`const`/`static`/untagged `use`
    inside `du_t3::program!`, and (2) 0-arg `zfn` synthesis in regular Rust
    `where` clauses.
- Resolve the NbE-to-monomorphization boundary R&D (see
  `semantics_probes/probe-28/NOTES.md` §2–§4) so `du-t3-macros` and
  `du-t3-driver` agree on one clean rule for `Value`-bounded domain parameters
  (`TensorLayout<NDims>`, `BufferStorage<N>`, `ColIndex<Bound>` / `Select<Len>`)
  and canonicalized runtime monomorphization (`Eval<...>` at runtime struct
  boundaries), eliminating remaining `TNat::Canonical` parameter bounds inside
  `program!` blocks (`examples/tensor/src/layout.rs`,
  `examples/registry/src/schema.rs`).
- Upgrade `cargo du-t3 new` / empty-dir `init` to scaffold a 3-crate workspace
  for the `new_project` flow (keeping non-destructive single-crate `init` when
  run inside an existing crate):
  1. `crates/<name>-macros` (`proc-macro = true`, `proc-macro2` + `quote` only):
     `builtin_lit!` and `builtin_expr!` proc-macro FFI rewriters emitting the
     core crate's type-level terms.
  2. `crates/<name>` (core library, depends on `du-t3` + `<name>-macros`):
     `#[doc(hidden)] pub use <name>_macros as __macros;` + starter
     `du_t3::program!` with one `zenum`, one `zstruct` (with `AsDynTrait`), one
     `decl zfn` + direct local `impl zfn`, and `impl Dom` blocks with `zfn`s
     and domain-attached `pub macro_rules! lit` / `expr` delegating to
     `$crate::__macros::builtin_*!`.
  3. `crates/<name>-tests` (consumer crate depending solely on `du-t3` + `<name>`):
     exercises `type X = Dom::lit!(...);`, `type Y = Dom::expr! { ... };`,
     `du_t3::assert_defeq::<..., ...>()`, runtime tests, and a `compile_fail`
     doctest.
- Refine the `new_feature` workflow (`docker/coder/assets/agents/new_feature.md`)
  and add Tier-2 zero-hole greenfield DX benchmarks (`new_project` from the
  3-crate scaffold + `new_feature` vertical slices across `core` `du_t3::program!`
  with `?name` stubbing, `<name>-macros` FFI extension, and positive +
  `compile_fail` tests).
- Emit trait-reflected metadata for domain-attached `macro_rules!` inside
  `impl zenum Dom` / `impl zstruct Dom` blocks so `du-t3-driver` can discover
  and inspect both local and cross-crate domain macros (`TNat::lit!`,
  `TVec::lit!`, `Dom::expr!`, etc.) via `tcx.all_impls(du_t3_core::Expr)` +
  `tcx.const_eval_poly` (zero string-matching):
  - Kernel (`du-t3-core::Dtt`): add `Dtt::ExprKind::DomainMacro<DomAsType>` and
    `pub trait DomainMacro: Expr { type Domain: Type; const NAME: &'static str; const DOC: &'static str; const SOURCE: &'static str; }`.
  - Macro (`du-t3-macros`): for each `[pub] macro_rules! <macro_name>` in a
    domain `impl` block, emit inside `pub mod <Domain>`:
    ```rust
    #[doc(hidden)]
    pub mod __macros_meta {
        #[doc(hidden)]
        pub mod <macro_name> {
            #[doc(hidden)]
            pub struct MacroMeta; // stamped with `quote_spanned! { macro_span => ... }`
            impl Dtt::Expr for MacroMeta {
                type __DttExprKind = Dtt::ExprKind::DomainMacro<super::super::AsType>;
            }
            impl Dtt::DomainMacro for MacroMeta {
                type Domain = super::super::AsType;
                const NAME: &'static str = "...";
                const DOC: &'static str = "...";
                const SOURCE: &'static str = "...";
            }
        }
    }
    ```
  - Driver (`du-t3-driver`): collect `DomainMacro` carriers in Phase 1 (span
    from `tcx.def_span(carrier_did)`, verbatim `DOC` + `SOURCE` via
    `tcx.const_eval_poly`, plus `span_to_snippet` for exact local formatting)
    and surface them in `list_domain`, `list_program`, `show_definition`,
    `inspect_hole`, and LSP hover.
- Add `cargo du-t3 check --core-dump [PATH]` (defaulting to
  `du-t3-core-dump-<timestamp>.tar.gz`) to bundle a self-contained issue-report
  archive for GitHub bug reports:
  1. `meta.json`: `cargo-du-t3` version, `rustc -vV`, target triple, OS/arch,
     CLI flags, `Cargo.toml` + `Cargo.lock` (no env vars or `$HOME` leaks).
  2. `dtt_diagnostics.json` + `program_summary.json`: structured Phase 2A/2B
     `DttDiagnostic`s and collected `ProgramSummary` / holes.
  3. `rustc_stderr.txt` + `rustc_diagnostics.jsonl`: all uncaught / raw
     non-DTT `rustc` errors and JSON diagnostics.
  4. `expanded/<crate>.rs`: full macro-expanded source (`-Zunpretty=expanded`)
     captured with the exact `rustc` invocation args.
  5. `sources/`: local crate `.rs` files (with a `--no-sources` option if a
     user wants diagnostics + metadata only), plus a stderr reminder to review
     the archive before uploading to a public issue.
