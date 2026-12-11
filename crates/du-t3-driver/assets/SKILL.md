---
name: du-t3
description: Write, verify, and interactively develop dependent-type-level Rust programs with `du-t3` (`du_t3::program!`), named `?name` typed holes, and `cargo du-t3` CLI / MCP tools.
---

# `du-t3` Workflow

`du-t3` (**Dependent Uniform Type Theory in Traits**) lowers `du_t3::program!`
into pure Rust traits so `rustc`'s trait solver performs type checking and
normalization, while `cargo-du-t3` enforces exhaustiveness, totality (SCT),
closed-world sealing, and interactive named typed holes (`?name`).

## Project Setup

- Always open files with `du_t3::setup!();` and write DTT definitions inside
  `du_t3::program! { ... }`.
- Always build, check, and test with **`cargo du-t3 check`** /
  **`cargo du-t3 test`** (never plain `cargo`), so `du-t3`'s proactive
  verification pass runs.

## Core Surface Syntax

- **Inductive types**: `zenum Name<T: Type> { Ctor<X: Bound>, ... }`
- **Indexed GADTs**:
  `zenum TVec<T: Type>: <N: TNat::AsTrait> -> Type { VNil<T> => TVec::AsTrait<T, N = TNat::Zero>, ... }`
- **Dependent records** (with optional runtime `const`/`fn` items & `AsDynTrait`):
  `zstruct Config { type Tag: Mode::AsTrait; const MAX: usize; fn label() -> &'static str; }`
- **First-class Pi signatures**: `decl zfn BinOp<T: Type>(X: ..., Y: ...): RetBound;`
- **Functions & associated functions**: `zfn Name<...>: RetBound { ... }` and
  `impl Dom { zfn Method<Self, ...>: RetBound { ... } }`
- **Ad-hoc Pi attachments**: `impl MyFn as MySig;`
- **Compute blocks**: `{ let X: Bound = Expr; tail }`
- **Inline struct literals**: `Config::AsTrait { type Tag = ...; const MAX: usize = 3; fn label() -> &'static str { "..." } }`
- **Definitional equality**: `fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}`

## Interactive `?name` Typed-Hole Workflow

When implementing non-trivial `zfn`s, matches, compute blocks, or nested
`zstruct`s, **use named typed holes (`?name`)** instead of guessing complex
type-level expressions:

1. Place unique named holes (`?base`, `?step`, `?lhs`, ...) in any expression,
   match arm, match scrutinee, `let` RHS, block tail, or struct-literal `type`
   field / type argument. (Anonymous `?` is rejected; names must be unique
   within a `zfn` and may be reused across separate `zfn`s.)
2. Inspect all holes with **`cargo du-t3 holes --json`** (or MCP `holes`):
   - `site` — exact syntactic position (`zfn_body`, `match_arm`, `match_scrutinee`, `let_rhs`, `block_tail`, `struct_field`, `struct_type_arg`)
   - `context` — every in-scope type/lifetime parameter and its bounds
   - `goal.direct` — maximal required trait/ATB bounds on the hole
   - `goal.indirect` — residual super-expression obligations (`CanCall`, `IsDefEq`)
   - `suggestions` — solver-validated `in_scope` variables, GADT-filtered `constructors` (including `zstruct` literals & Pi attachments), and matching `functions`
3. Speculatively test and apply fills with
   **`cargo du-t3 fill-hole <hole> "<expr>" [--apply] --json`** (or MCP
   `fill_hole` — supports progressive refinement with new sub-holes like
   `TNat::Succ<?rest>`, and only writes to disk when `--apply` / `apply: true`
   passes typechecking).

## Other Useful Commands

- `cargo du-t3 list --json` — list all `zenum`, `zstruct`, `decl zfn`, `zfn`, and holes
- `cargo du-t3 show-definition <Name> --json` — print the original surface definition snippet
- `cargo du-t3 eval "<expr or block>" --json` — evaluate a type-level expression or full `du_t3::program!` block (`{ let ...; match ... }`, inline `zstruct`s) + infer its type
- `cargo du-t3 check-eq "<lhs>" "<rhs>" --json` — decide `IsDefEq`
- `cargo du-t3 suggest-arms <Domain>` — generate paste-ready match arms + ATB hints
- `cargo du-t3 doctor` — verify toolchain pin (`1.99.1`), `rustc-dev`, and `rust-src`

## Common Pitfalls

- When matching an indexed GADT (`TVec`, `TFin`, etc.), bind every index ATB on
  the scrutinee (`match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> { ... }`).
- Every domain trait is `Dom::AsTrait<...>` and its reflected type is
  `Dom::AsType<...>`.
- Use `du_t3::std::*` (`TBool`, `TNat`, `TOrdering`, `TFin`, `TOption`,
  `TResult`, `TPair`, `TList`, `TVec`, `TFn`, plus `TNat::lit!(n)`).
