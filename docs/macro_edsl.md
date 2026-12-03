# Architecture of `crates/du-t3-macros`

`crates/du-t3-macros` implements the single `#[proc_macro] pub fn program(...)`
entry point, re-exported to users by the `du-t3` facade as `du_t3::program!`.
It uses only `proc-macro2` and `quote` — **never `syn`** — and performs
strictly local, syntactic compilation without any cross-item symbol table.

---

## 1. Module Layout

```text
crates/du-t3-macros/src/
├── lib.rs             # Thin #[proc_macro] pub fn program(...) + doctests
├── convention.rs      # Single source of truth for fixed ABI names
├── diagnostics.rs     # Spanned Error -> quote_spanned! compile_error!
├── syntax/
│   └── mod.rs         # Surface AST (Item, Zenum, Zstruct, DeclZfn, Zfn, Body, ...)
├── parse/
│   ├── mod.rs         # parse_items (top-level dispatch)
│   ├── cursor.rs      # Angle-bracket-aware Cur with Span tracking
│   ├── domain.rs      # parse_zenum, parse_zstruct, parse_decl_zfn, params/args
│   └── zfn.rs         # parse_zfn, parse_match, parse_braced_body, try_struct_lit
├── analyze/
│   └── mod.rs         # Pure local analysis & token rewriting helpers
└── emit/
    ├── mod.rs         # expand(&[Item]) + shared formation/generic builders
    ├── zenum.rs       # emit_zenum
    ├── zstruct.rs     # emit_zstruct
    ├── decl_zfn.rs    # emit_decl_zfn
    └── zfn.rs         # emit_zfn (standalone, zfn as, _match_k, _block_k, _struct_k, witness)
```

---

## 2. Pipeline & Type Flow Diagram

```text
  proc_macro::TokenStream
            │
            │  .into()  (lib.rs::program)
            ▼
  proc_macro2::TokenStream
            │
            │  parse::cursor::Cur::new
            ▼
  parse::cursor::Cur { toks: Vec<TokenTree>, pos: usize, end_span: Span }
            │
            │  parse::parse_items(&mut Cur)
            │    ├── parse::domain::{parse_zenum, parse_zstruct, parse_decl_zfn}
            │    └── parse::zfn::{parse_zfn, parse_match, parse_braced_body, try_struct_lit}
            ▼
  Result<Vec<syntax::Item>, diagnostics::Error>
            │
            ├── Err(Error { span, msg }) ──▶ Error::into_compile_error()
            │                                  └──▶ quote_spanned! { span => compile_error!(#msg); }
            │
            └── Ok(Vec<syntax::Item>)
                      │
                      │  emit::expand(&[Item])
                      │    │
                      │    ├── Item::Zenum(Zenum)
                      │    │     ├── analyze::ctor_view ──▶ CtorView { generics, coords, ret_coords, ret_indices, sigma, fields }
                      │    │     ├── analyze::{rewrite_self, apply_sigma, is_self_astrait, subst_idents}
                      │    │     └── emit::zenum::emit_zenum ──▶ pub mod Dom { formation, intro, elim, AsTrait, conv }
                      │    │
                      │    ├── Item::Zstruct(Zstruct)
                      │    │     ├── analyze::fn_param_names
                      │    │     └── emit::zstruct::emit_zstruct ──▶ pub mod Dom { ..., Interface, Data, projections }
                      │    │
                      │    ├── Item::DeclZfn(DeclZfn)
                      │    │     ├── analyze::{is_type_bound, collect_calls}
                      │    │     └── emit::decl_zfn::emit_decl_zfn ──▶ pub mod Sig { ..., Lambda, Eval<AllArgs...>, Apply }
                      │    │
                      │    └── Item::Zfn(Zfn)
                      │          ├── FnKind { sig, telescope, ret, sig_obligs, self_sig } + St { block_counter, match_counter, struct_counter }
                      │          ├── analyze::{collect_calls, collect_self_call_args, capture_closure, subst_param, subst_lets, rewrite_scope}
                      │          └── emit::zfn::emit_zfn
                      │                ├── Direct param match ──▶ Body: Eval<...> clauses + _match_0_check
                      │                ├── Expr/nested match  ──▶ _match_k (standalone child module) + _match_k_check
                      │                ├── Body::Lets         ──▶ _block_k (Capture, ComputeBlock, LocalCapture)
                      │                ├── Body::StructLit    ──▶ _struct_k (Carrier + Dom::Interface impl)
                      │                └── Body::Expr         ──▶ direct Body: Eval<...> clause
                      ▼
  proc_macro2::TokenStream
            │
            │  .into()  (lib.rs::program)
            ▼
  proc_macro::TokenStream
```

---

## 3. Core AST Types (`syntax/mod.rs`)

```text
Item
 ├── Zenum   { name: Ident, params: Vec<Param>, indices: Vec<Param>, ctors: Vec<Ctor> }
 │            └── Ctor { name: Ident, args: Vec<Arg>, ret: Option<TokenStream> }
 ├── Zstruct { name: Ident, params: Vec<Param>, items: Vec<StructItem> }
 │            └── StructItem::{ Type{name,bound} | Const{name,ty} | Fn{name,sig} }
 ├── DeclZfn { name: Ident, args: Vec<Param>, ret: TokenStream }
 └── Zfn     { name: Ident, sig: Option<Vec<Ident>>, args: Vec<Param>, ret: TokenStream,
               uses: Vec<TokenStream>, body: Body }

Body
 ├── Expr(TokenStream)
 ├── Match(Match { span: Span, scrut: TokenStream, ty: TokenStream, arms: Vec<Arm> })
 │          └── Arm { ctor: Vec<Ident>, args: Vec<Arg>, body: Body }
 ├── Lets(Vec<Let { name, bound, rhs }>, TokenStream)
 └── StructLit(StructLit { dom: Vec<Ident>, targs: Vec<TokenStream>, items: Vec<LitItem> })
                └── LitItem::{ Type{name,rhs} | Const{name,ty,rhs} | Fn{name,sig,body} }
```

---

## 4. Stage 1 — Parsing (`parse/`)

The hand-rolled parser operates directly on a flat `Vec<TokenTree>` inside
`Cur`:

- **Span precision**: `Cur::span()` tracks the exact `Span` of the current
  token (falling back to the stream's last token at EOF) so every syntax error
  surfaces via `quote_spanned! { span => compile_error!(#msg); }` directly on
  the offending token.
- **Angle-bracket depth tracking**:
  - `take_until_punct(c)` and `split_commas(ts)` track `<`/`>` depth so commas
    and colons inside nested generics never split prematurely.
  - `take_until_ident("as")` tracks `<`/`>` depth so qualified-projection
    scrutinees like `match <I as Pair::Interface<T1, T2>>::Fst as Nat::AsTrait`
    stop at the outer `as` rather than the inner `as`.
  - `take_angle()` normalizes inner closing `>` tokens to `Spacing::Alone` so
    nested `>>` never fuses into a right-shift operator.
- **Attribute skipping**: `skip_attrs()` skips `#[...]` (including `///` doc
  comments) at top-level items, `zenum` constructors, `zstruct` items, match
  arms, and struct-literal items.
- **Speculative rollback for struct literals**: `try_struct_lit` saves `c.pos`,
  attempts to parse `Path::AsTrait<TArgs...> { items }`, and restores `c.pos`
  on mismatch so ordinary expressions like `Nat::Succ<N>` or `Pair::Fst<...>`
  fall through untouched.
- **Strict EOF validation**: `parse_zfn` and `parse_ctor` verify `eof()` after
  their bodies so stray trailing tokens are never silently discarded.

---

## 5. Stage 2 — Localized Analysis & Rewriting (`analyze/mod.rs`)

All analysis functions are pure, local transformations over AST nodes and
`TokenStream`s:

| Function | Input → Output | Purpose |
|---|---|---|
| `ctor_view` | `(&Zenum, &Ctor) → Option<CtorView>` | Separates uniform parameter coordinates from fields, desugars fresh index binders (`Tail: Vec::AsTrait<T, N = NPrev>` → `NPrev ↦ Tail::N`), resolves `ret_indices`, computes `sigma`, and rewrites `Dom::*` self-references to `super::*`. |
| `is_type_arg` / `detect_targs` | `(&[TokenStream], scope) → Vec<TokenStream>` | Syntactically identifies `: Type` arguments for `Sig::Apply` and `_block_k::ComputeBlock`: either an in-scope `Type`-bound identifier or a path ending in `::AsType`. |
| `collect_calls` / `collect_self_call_args` | `(&TokenStream, scope) → Vec<Oblig>` | Bottom-up (inner-first) scan finding every `Path::Call<...>` (`Callee::Body: Callee::Eval<...>`) and `Path::Apply<...>` (`F: Sig::Eval<...>`) occurrence, plus self-call argument extraction for instantiating signature obligations. |
| `capture_closure` | `(&TokenStream, ambient) → Vec<(Ident, TokenStream)>` | Fixed-point transitive closure of ambient variables mentioned in a scan (including variables referenced inside bounds of captured variables), preserving declaration order. |
| `subst_param` / `subst_idents` | `(&TokenStream, ...) → TokenStream` | Substitutes matched parameter `Param` with `Ctor<...>` and qualifies `Param::Idx` projections as `<Ctor<...> as Dom::HasElim<Params...>>::Idx` in remaining bounds. |
| `rewrite_scope` | `(&TokenStream, &[Ident]) → TokenStream` | Rewrites in-scope term names to `Self::Name` inside `_block_k`'s `Capture` and `ComputeBlock` trait definitions. |
| `subst_lets` | `(&TokenStream, &[Let]) → TokenStream` | Transitively substitutes earlier `let` identifiers with their right-hand sides for `ComputeBlock`'s `where`-clause (avoiding `E0275` on `Self::LetVar`). |
| `split_scrut_type` | `&TokenStream → Option<ScrutType>` | Splits `Path::AsTrait<Params..., Idx [: Bound] = Value, ...>` into its domain path, positional params, and ATB index bindings. |
| `fn_param_names` | `&TokenStream → Result<Vec<TokenStream>, String>` | Extracts parameter identifiers from a `zstruct` runtime `fn` signature for `AsTrait` → `Interface` forwarding. |

---

## 6. Stage 3 — Emission (`emit/`)

- **Shared formation builder (`emit::emit_formation_mod`)**: `zenum`, `zstruct`,
  and `decl zfn` all invoke the same helper to emit `pub mod formation`
  (`seal::Sealed`, `Gate`, `AsType`, `impl Type`, `Dtt::IsDtt`), guaranteeing
  identical formation layout across all domains.
- **Unified `zfn` / `zfn as Sig` lowering (`emit/zfn.rs`)**:
  - `FnKind { sig, telescope, ret, sig_obligs, self_sig }` abstracts the header
    and clause head (`impl Eval<...> for Body` vs. `impl Sig::Eval<...> for Body`),
    while `lower_body`, `lower_nested_match`, `lower_block`, `lower_struct_lit`,
    and `emit_witness` are shared identically across both forms.
  - Per-module counter state `St` guarantees collision-free child module names
    (`_match_1`, `_match_2`, ..., `_block_0`, ..., `_struct_0`, ...).
  - Every emitted module opens with `use super::*;` so `du_t3::prelude::*` and
    sibling domains remain visible at any nesting depth.
- **Self-contained lint allowances**: `emit::module_allow` stamps
  `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` onto
  every emitted module (`zenum`, `zstruct`, `decl zfn`, `zfn`, and `_match_k`).
  Lint levels are inherited lexically, so nested `formation` / `intro` / `elim`
  / `conv` / `_match_k_check` / `_block_k` / `_struct_k` submodules are covered
  too, and `du_t3::program!` blocks compile warning-free with no crate-level
  `#![allow(...)]` (rustc's `non_snake_case` also fires on module names such as
  `pub mod Nat`).
- **Empty block invariant**: `du_t3::program! {}` parses to `Ok(vec![])` and
  expands to an empty `TokenStream`.

---

## 7. Known Syntactic Boundaries

Because `du_t3::program!` performs no cross-item lookup:
- `Sig::Apply<...>` assumes `: Type` parameters precede the function term `F`,
  which precedes the term arguments (Type-first telescope convention).
- Struct literals are recognized in `zfn` body and `match` arm body positions
  (not nested inside arbitrary sub-expressions).
- Compute blocks (`{ let ...; expr }`) must terminate in an expression rather
  than a `match`.
- Every `convention.rs` constant must stay aligned with `crates/du-t3` and
  `crates/du-t3-driver`.
