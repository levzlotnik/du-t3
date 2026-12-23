# TODOs

- [x] Trim `match <scrut> as <Dom::AsTrait<...>>` so `as <...>` is optional when
  `<scrut>` is an in-scope variable whose type is already known in `ambient`
  (done in Phase 1.1: `zfn` parameters, match-arm pattern bindings, and `let`
  bindings; `du-t3-driver` still requires the explicit `as Dom::AsTrait<..., Idx = ...>`
  form when an indexed `zenum` variable carries no index binding in scope).
- Infer ATB index bindings for an indexed `zenum` variable that carries no index
  in scope (`V: Vec::AsTrait<T>` → `N = V::N`), which needs the index's declared
  bound and is therefore not syntactically available to `du-t3-macros`.
- Add `:=` definitional-equality syntax (`IsDefEq`) and allow regular Rust
  items (`fn`, `impl`, `struct`, `trait`, `type`, `const`, `use`) inside
  `du_t3::program!`, rewriting pure userspace `Value`-color bounds & `where`
  clauses into the internal ABI obligations `rustc` needs:
  - ATB index equalities `I: Dom::Value<Idx := X>` (avoiding Rust's purely
    syntactic `Idx = X`, which fails `E0271` on unevaluated `zfn` calls and
    `E0283` on `impl` blocks) → `I: Dom::Value<__NF: Dom::Canonical<Idx: IsDefEq<X>>>`.
  - Top-level `where` predicates `L := R` → `L: IsDefEq<R>` (plus exploring
    inference-driving projection unification for constructor-pattern RHS like
    `matmul`'s `Shape2<R, K>`, where bare `IsDefEq` fails `E0283`).
  - Partial-reduction generic kernels (`examples/tensor/src/ops.rs`) rewriting
    `Fn<Args...>: RetDom::Value` into the needed `__CanCall` / `Canonical`
    obligations so users never write `Dtt::Evaluator: ...__CanCall` or
    `HasEval<__NF = ...>`.
- Fix `du-t3-macros` `Eval<Param>` bridging when a `Value`-bounded parameter
  (e.g. `impl<NDims: TNat::Value> TensorLayout<NDims>` or `zfn Select<Len: TNat::Value, ...>`)
  appears inside another domain's type argument (`ColIndex::AsType<Len>`,
  `TensorLayout::Value<NDims>`), eliminating the remaining `TNat::Canonical`
  parameter bounds inside `program!` blocks (`examples/tensor/src/layout.rs`,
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
