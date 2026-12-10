# Architecture of `crates/du-t3-macros`

`crates/du-t3-macros` implements the single `#[proc_macro] pub fn program(...)`
entry point, re-exported to users by the `du-t3` facade as `du_t3::program!`.
It uses only `proc-macro2` and `quote` — **never `syn`** — and performs
strictly local, syntactic compilation without any cross-item symbol table
(the one exception is purely intra-block: an `impl Dom { ... }` block is
matched against the `zenum` / `zstruct` declared next to it, see §6).

---

## 1. Module Layout

```text
crates/du-t3-macros/src/
├── lib.rs             # Thin #[proc_macro] pub fn program(...) + doctests
├── tokens.rs          # Leaf token primitives: split/angle/path helpers + recursive group walkers
├── convention.rs      # Single source of truth for the fixed ABI names emitters route through
├── diagnostics.rs     # Spanned Error -> quote_spanned! compile_error!
├── syntax/
│   ├── mod.rs         # Item + re-exports of the surface AST
│   ├── params.rs      # Param, LifetimeParam, Arg, Telescope
│   ├── domain.rs      # Zenum, Ctor, Zstruct, StructItem, DeclZfn
│   ├── zfn.rs         # Zfn, Body, Match, Arm, Let, StructLit, LitItem
│   └── attached.rs    # ImplBlock, ImplItem, MacroDef, RustItem
├── parse/
│   ├── mod.rs         # parse_items (top-level dispatch, incl. `impl`)
│   ├── cursor.rs      # Angle-bracket-aware Cur with Span tracking
│   ├── rust_item.rs   # take_rust_item: pass-through item scanner
│   ├── common.rs      # parse_path, parse_generics (lifetimes + params), parse_where, parse_arg
│   ├── domain.rs      # parse_zenum, parse_zstruct, parse_decl_zfn
│   ├── zfn.rs         # parse_zfn (header, where, uses)
│   ├── body.rs        # parse_body_form: match, braced let block, expression
│   ├── struct_lit.rs  # try_struct_lit + parse_lit_items
│   └── impl_block.rs  # parse_impl_block: [pub] macro_rules!, associated zfn, pass-through items
├── analyze/
│   ├── mod.rs         # Re-exports only (never imports parse or emit)
│   ├── telescope.rs   # is_type_bound, is_type_arg, partition_telescope, split_pat_args, fn_forward / fn_generic_params
│   ├── rewrite.rs     # rewrite_self, apply_sigma, rewrite_scope, subst_lets, subst_idents, subst_param
│   ├── calls.rs       # unified Call/Apply scanner + Oblig + dedup_obligs
│   ├── capture.rs     # token_occurs, capture_closure, capture_lifetimes, scan_* flatteners
│   ├── scrut.rs       # ScrutType, split_scrut_type, resolve_match_ty, arm_field_bound, astrait_conjunct
│   ├── ctor.rs        # CtorView, ctor_view, desugar_field_binders
│   ├── inline_lit.rs  # InlineStructLit, recognize_inline_struct_lit
│   └── receiver.rs    # Self receiver sugar: __Self parameter, impl telescope, Self rewrite
├── ir/
│   ├── mod.rs         # Re-exports of the pure lowering IR
│   ├── common.rs      # TypeParam, TelescopeSpec, ScopeNesting, ChildMod
│   ├── cascade.rs     # CascadeSpec, CascadeBody, Precond, RetSpec
│   ├── match_.rs      # MatchCaptureSpec, ArmSpec, ArmBody, ScrutAtbCheck
│   ├── pi.rs          # PiSigSpec, PiImplSpec
│   └── carrier.rs     # BlockSpec, LetSpec, CarrierSpec
├── lower/
│   ├── mod.rs         # lower_zfn / lower_zfn_in, LowerCtx
│   ├── precond.rs     # return-bound precondition extraction (`__PreK`) & Self-bound rewriting
│   ├── body.rs        # expression / block / struct-lit / nested-match body lowering
│   ├── match_.rs      # unified top-level, nested, and expr-scrutinee match lowering
│   ├── pi.rs          # lower_decl_zfn and lower_zfn_as_sig
│   └── carrier.rs     # lower_block, lower_struct_lit, rewrite_inline_struct_lits
└── emit/
    ├── mod.rs         # expand(&[Item]) + same-block domain lookup and attached-item merging
    ├── render.rs      # where_ts, angle, assoc_type_decl, ts_decls, decls_with_lifetimes, life_names / life_phantoms, impl_head*, phantom_tuple, module_allow
    ├── oblig.rs       # normalize_where_pred, where_obligs, unified user_where_obligs
    ├── meta.rs        # single writer of __DTT_META + Dtt::IsDtt<Zfn> on InputArgs
    ├── attached.rs    # impl Dom: target diagnostic, associated zfn, pass-through items
    ├── macro_def.rs   # [pub] macro_rules! lowering (hidden definition + documented re-export)
    ├── domain/
    │   ├── mod.rs
    │   ├── formation.rs      # the shared pub mod formation
    │   ├── pi.rs             # emit_pi (decl zfn positional Input/Domain/Apply + uniform domain)
    │   ├── zenum/
    │   │   ├── mod.rs        # emit_zenum
    │   │   ├── ctor.rs       # intro ctor items + conv HasElim impl
    │   │   └── elim.rs       # inlined Matcher arms
    │   └── zstruct/
    │       ├── mod.rs        # emit_zstruct
    │       ├── items.rs      # Interface / AsTrait item decls + receiver-aware forwarding
    │       ├── elim.rs       # elim module
    │       ├── data.rs       # stateful Data newtype, accessors, AsTrait forward, conv
    │       └── dyn_trait.rs  # object-safe AsDynTrait trait + blanket impl
    └── cascade/
        ├── mod.rs            # emit_cascade (standalone zfn) + emit_child_mod dispatch
        ├── traits.rs         # Input, InputArgs, InInput, ImplCompute, Domain, InDomain, Carrier, CanCall, Call, scope imports, __PreK pins
        ├── match_.rs         # _match_k capture module: DomainAsType, Arm*, Motive, Matcher, => ! arms
        ├── pi_impl.rs        # emit_pi_impl (zfn as Sig: Witness, AsTerm, InputArgs, ImplCompute, Carrier, CanCall, Call)
        └── carrier.rs        # _block_k and _struct_k emission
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
            │    ├── parse::impl_block::parse_impl_block
            │    └── parse::zfn::parse_zfn → parse::body / parse::struct_lit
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
                      │    │     ├── analyze::{rewrite_self, apply_sigma, is_self_astrait}
                      │    │     └── emit::domain::zenum::emit_zenum ──▶ pub mod Dom { formation, intro, elim, AsTrait, conv, <attached items> }
                      │    │
                      │    ├── Item::Zstruct(Zstruct)
                      │    │     ├── analyze::fn_param_names
                      │    │     └── emit::domain::zstruct::emit_zstruct ──▶ pub mod Dom { ..., Interface, Data, projections, <attached items> }
                      │    │
                      │    ├── Item::DeclZfn(DeclZfn)
                      │    │     ├── lower::pi::lower_decl_zfn ──▶ ir::PiSigSpec
                      │    │     └── emit::domain::pi::emit_pi ──▶ pub mod Sig { ..., Input, Domain, Lambda, AsTrait, Apply }
                      │    │
                      │    ├── Item::Zfn(Zfn)
                      │    │     ├── lower::{lower_zfn, lower_zfn_as_sig} ──▶ ir::CascadeSpec / ir::PiImplSpec
                      │    │     │     ├── Body::Match     ──▶ ir::MatchCaptureSpec (_match_k: DomainAsType, Arm*, Motive, Matcher, => ! arms)
                      │    │     │     ├── Body::Lets      ──▶ ir::BlockSpec (_block_k: Capture, ComputeBlock, LocalCapture)
                      │    │     │     ├── Body::StructLit ──▶ ir::CarrierSpec (_struct_k: Carrier + Dom::Interface impl)
                      │    │     │     └── Body::Expr      ──▶ CascadeBody::Direct (impl ImplCompute for InputArgs)
                      │    │     └── emit::cascade::{emit_cascade, emit_pi_impl} ──▶ pub mod Fn { InputArgs, ImplCompute, Domain, Carrier, CanCall, Call, ... }
                      │    │
                      │    └── Item::Impl(ImplBlock)          (* merged into the target domain's `pub mod Dom` *)
                      │          ├── target not declared in this block ──▶ spanned compile_error! on the target
                      │          └── emit::attached::emit_impl_block
                      │                ├── ImplItem::Macro ──▶ hidden macro_rules! + `pub use ... as name` / `pub(crate) use ... as name`
                      │                ├── ImplItem::Zfn   ──▶ analyze::desugar_associated (Self → __Self, impl params prepended)
                      │                │                     └── lower::lower_zfn_in + emit::cascade (nested module, `ScopeNesting::InDomain`)
                      │                └── ImplItem::Rust   ──▶ the Rust item, verbatim
                      ▼
  proc_macro2::TokenStream
            │
            │  .into()  (lib.rs::program)
            ▼
  proc_macro::TokenStream
```

---

## 3. Core AST Types (`syntax/`)

`Item` and the re-exports live in `syntax/mod.rs`; `Param` / `Arg` /
`Telescope` in `syntax/params.rs`, the domain declarations in
`syntax/domain.rs`, the clause-function bodies in `syntax/zfn.rs`, and the
`impl Dom` block in `syntax/attached.rs`.

```text
Item
 ├── Zenum   { name: Ident, lifetimes: Vec<LifetimeParam>, params: Vec<Param>, indices: Vec<Param>, ctors: Vec<Ctor> }
 │            └── Ctor { name: Ident, args: Vec<Arg>, ret: Option<TokenStream> }
 ├── Zstruct { name: Ident, lifetimes: Vec<LifetimeParam>, params: Vec<Param>, where_preds: Vec<TokenStream>, items: Vec<StructItem> }
 │            └── StructItem::{ Type{name,bound} | Const{name,ty} | Fn{name,sig,default_body: Option<TokenStream>} }
 ├── DeclZfn { name: Ident, lifetimes: Vec<LifetimeParam>, args: Vec<Param>, ret: TokenStream, where_preds: Vec<TokenStream> }
 ├── Zfn     { attrs: TokenStream, name: Ident, lifetimes: Vec<LifetimeParam>, sig: Option<Vec<Ident>>, args: Vec<Param>, ret: TokenStream,
 │             where_preds: Vec<TokenStream>, uses: Vec<TokenStream>, body: Body }
 └── Impl    { span: Span, lifetimes: Vec<LifetimeParam>, params: Vec<Param>, target: Ident, target_args: Vec<TokenStream>, items: Vec<ImplItem> }
              └── ImplItem::{ Macro(MacroDef { attrs, is_pub, name, body })
                             | Zfn(Zfn)
                             | Rust(RustItem { attrs, tokens }) }

Param ::= { name: Ident, bound: TokenStream }
          (* empty `bound` = omitted; in a zfn telescope `Self<Refinements...>` keeps its refinements in `bound` *)
LifetimeParam ::= { name: Ident, bound: Option<TokenStream> }
                 (* `'a` / `'a: 'b`; rendered as `&'a ()` inside a PhantomData tuple *)

Body
 ├── Expr(TokenStream)
 ├── Match(Match { span: Span, scrut: TokenStream, ty: Option<TokenStream>, arms: Vec<Arm> })
 │          └── Arm { ctor: Vec<Ident>, args: Vec<Arg>, body: Body }
 ├── Lets(Vec<Let { name, bound, rhs }>, Box<Body>)   (* the tail is any body form *)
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
  - `take_until_punct(c)`, `take_until_ident_or_punct`, `take_until_brace`,
    and `take_until_brace_or_ident` share one depth-aware scanner
    (`Cur::take_until`) so commas and colons inside nested generics never
    split prematurely, and `where` / `as` keywords inside `<...>` are ignored.
  - `take_until_brace_or_ident("as")` stops at the outer `as` *or* the arm
    block, so qualified-projection scrutinees like
    `match <I as Pair::Interface<T1, T2>>::Fst as Nat::AsTrait` parse cleanly
    and the `as ...` annotation is simply optional.
  - `take_angle()` normalizes inner closing `>` tokens to `Spacing::Alone` so
    nested `>>` never fuse into a right-shift operator.
- **Generics: lifetimes + optional parameter bounds and `where` clauses**:
  `parse_generics` splits a `<...>` list into leading lifetime parameters
  (`'a`, `'a: 'b`) and type parameters, and `parse_params` accepts `Name`
  without `: Bound` (an empty `bound`). `parse_where` collects the predicates
  of an optional trailing `where` clause on `zfn`, `decl zfn`, and `zstruct`.
  A `zstruct` `fn` item may end at `;` or carry a `{ ... }` default body. A `:`
  that is followed by nothing is an error wherever a bound
  is mandatory — a parameter (`T:`), a `let` binding (`let X: = Y;`), a
  constructor or match-pattern argument (`Head:`), and a `zstruct` item
  (`type Tag:;`) — so no dangling `: ;` can ever reach the emitters. Only the
  `zfn` telescope admits the refined receiver `Self<Refinements...>` (a
  parameter without `:` whose tokens form an angle group); everywhere else
  such a parameter is an error.
- **Module-attached `impl` blocks**: after the `impl` keyword,
  `parse_impl_block` reads an optional `<Params...>`, the target identifier,
  an optional `<Args...>`, and the brace body. Inside the body each item is
  one of:
  - `pub macro_rules! name { rules }` or `macro_rules! name { rules }`
    (the `pub` is recognized only directly in front of `macro_rules`);
  - `zfn` / `zfn as Sig`, parsed by the ordinary `parse_zfn`;
  - any other Rust item, collected by `parse::rust_item::take_rust_item` up to
    its first top-level `;` or `{ ... }` body (angle-depth aware), so `fn`,
    `const`, `type`, `trait`, `impl`, `use`, and `mod` items all pass through
    intact. A `const`, `static`, `type`, or `use` item always ends at its `;`:
    a brace initializer (`const X: u32 = { 1 };`) or braced import list
    (`use a::{b, c};`) is an opaque group, never the item's body. A `const`
    followed by `fn` / `unsafe fn` / `extern "C" fn` is a function and keeps a
    brace body. In a `const` / `static` initializer (after the first top-level
    `=`), a `<` is treated as a comparison unless preceded by `::` or `as`, so
    `pub const MASK: u32 = 1 << 4;` and `pub const ORDERED: bool = A < B;`
    never open an angle level and their `;` still ends the item.
  A nested `decl`, `zenum`, or `zstruct` inside an `impl` body is a spanned
  error.
- **Composable compute blocks**: `parse::body::parse_braced_body` collects `let` statements
  and then parses the tail with the ordinary `parse_body_form`, so a block may
  end in an expression, a `match`, a struct literal, or a nested block.
- **Attribute collection**: `take_attrs()` collects `#[...]` attributes
  (including `///` doc comments) instead of skipping them. The attributes of
  an `impl` item or a `zfn` are carried onto the emitted item — a doc comment
  on a `zfn` documents its module — while the attributes of `zenum`,
  `zstruct`, and `decl zfn` headers are still skipped.
- **Speculative rollback for struct literals**: `parse::struct_lit::try_struct_lit` saves `c.pos`,
  attempts to parse `Path::AsTrait<TArgs...> { items }`, and restores `c.pos`
  on mismatch so ordinary expressions like `Nat::Succ<N>` or `Pair::Fst<...>`
  fall through untouched.
- **Strict EOF validation**: `parse_zfn` and `parse_ctor` verify `eof()` after
  their bodies so stray trailing tokens are never silently discarded.

---

## 5. Stage 2 — Localized Analysis & Rewriting (`analyze/`)

All analysis functions are pure, local transformations over AST nodes and
`TokenStream`s:

| Function | Input → Output | Purpose |
|---|---|---|
| `ctor_view` | `(&Zenum, &Ctor) → Option<CtorView>` | Separates uniform parameter coordinates from fields, desugars fresh index binders (`Tail: Vec::AsTrait<T, N = NPrev>` → `NPrev ↦ Tail::N`), resolves `ret_indices`, computes `sigma`, and rewrites `Dom::*` self-references to `super::*`. |
| `is_type_arg` | `(&TokenStream, scope) → bool` | Syntactically identifies a `: Type` argument for `Sig::Apply`: an in-scope `Type`-bound identifier or a path ending in `::AsType`. Unbounded and Rust-trait-bounded parameters are not `Type` arguments. |
| `collect_calls` / `collect_self_call_args` | `(&TokenStream, scope) → Vec<Oblig>` | Both are thin views over one bottom-up (inner-first) `calls::scan_call_sites` walk: `collect_calls` lowers every `Path::Call<...>` (`(): Callee::CanCall<...>`) and `Path::Apply<...>` (`<F as Sig::AsTrait<...>>::InputArgs<...>: Sig::InDomain<...>`); `collect_self_call_args` extracts the argument lists of recursive `SelfName::Call<...>` sites. |
| `capture_closure` | `(&TokenStream, ambient) → Vec<(Ident, TokenStream)>` | Fixed-point transitive closure of ambient variables mentioned in a scan (including variables referenced inside bounds of captured variables), preserving declaration order. |
| `capture_lifetimes` | `(&TokenStream, caps, lifetimes) → Vec<LifetimeParam>` | Ambient lifetimes mentioned by a block / carrier scan, either directly or inside a captured type variable's bound; an occurrence is a `Punct('\'')` followed by the lifetime's identifier. |
| `subst_param` / `subst_idents` | `(&TokenStream, ...) → TokenStream` | Substitutes matched parameter `Param` with `Ctor<...>` and qualifies `Param::Idx` projections as `<Ctor<...> as Dom::HasElim<Params...>>::Idx` in remaining bounds. All rewrites that recurse through delimited groups ride the `tokens::rewrite_groups` engine. |
| `rewrite_scope` | `(&TokenStream, &[Ident]) → TokenStream` | Rewrites `let`-bound names to `Self::Name` inside `_block_k`'s `ComputeBlock` let bounds and the result bound (and the result body of a block tail). An identifier that is an ATB binding label (`N = ...`) is a name, not a value, and is never rewritten. |
| `subst_lets` | `(&TokenStream, &[Let]) → TokenStream` | Transitively substitutes earlier `let` identifiers with their right-hand sides for `ComputeBlock`'s `where`-clause (avoiding `E0275` on `Self::LetVar`), including the obligations of a `match` / struct-literal block tail. |
| `split_scrut_type` | `&TokenStream → Option<ScrutType>` | Splits `Path::AsTrait<Params..., Idx [: Bound] = Value, ...>` into its domain path, positional params, and ATB index bindings. |
| `astrait_conjunct` / `resolve_match_ty` | `&TokenStream → Option<TokenStream>` / `(&Match, ambient) → Result<TokenStream, Error>` | Splits a top-level `+` conjunction (`Self: Dom::AsTrait<...> + ExtraBound`) and picks its `Dom::AsTrait<...>` conjunct, which an inferred `match` uses as its scrutinee type. `resolve_scrut` parses that type once into a `ResolvedScrut`. |
| `arm_field_bound` | `(&TokenStream, &ScrutType) → TokenStream` | Maps one match-arm field bound to the bound `_match_k::Matcher`'s GAT restates: an arm `Dom::AsTrait<...>` narrowing a `TypeCheck<T>` field is mapped back to `TypeCheck<Dom::AsType<...>>` when the scrutinee fixes `T` through a positional parameter **or an ATB-bound `Type` index**; `Interface` witnesses, recursive fields, and other-domain `AsTrait` bounds are restated verbatim. |
| `recognize_inline_struct_lit` | `(&[TokenTree], usize) → Option<InlineStructLit>` | Recognizes an inline `Path::AsTrait [<TArgs>]? { items }` starting at a token position, without consuming anything. |
| `fn_forward` | `&TokenStream → Result<(Receiver, Vec<TokenStream>), String>` | Extracts the receiver kind (`&self`, `&mut self`, `self`, …) and the non-receiver parameter identifiers from a `zstruct` runtime `fn` signature, so `AsTrait` forwards through `self.0` (with receiver) or `I::name` (associated). `fn_generic_params` supplies a forwarding turbofish for generic methods. |
| `desugar_associated` | `(&mut Zfn, &ImplBlock, &[Param]) → Result<(), Error>` | Applies the `Self` receiver sugar of an associated `zfn`: `Self` becomes the parameter `__Self: Dom::AsTrait<target_args...>` (refined by `Self<...>`, or replaced by an explicit `Self: Bound`), every other `Self` in bounds, `where` predicates, `use` items, and the body becomes `__Self` (runtime `fn` bodies are never entered), an inferred `match Self` receives the receiver's point judgement — the `Dom::AsTrait<...>` conjunct of a compound `Self: Dom::AsTrait<...> + ExtraBound` — as its scrutinee type (with the domain's declared index bounds completing any unbounded `Idx = ...` binding), the `impl` parameters are prepended to the telescope, and a parameter that redeclares one of them is rejected. |

---

## 6. Stage 3 — Emission (`emit/`)

- **Shared formation builder
  (`emit::domain::formation::emit_formation_mod`)**: `zenum`, `zstruct`, and
  `decl zfn` all invoke the same helper to emit `pub mod formation`
  (`seal::Sealed`, `Gate`, `AsType`, `impl Type`, `Dtt::IsDtt`), guaranteeing
  identical formation layout across all domain kinds. The helper takes the
  lifetime-aware declaration, the application argument list, and a parallel
  `PhantomData` list (`&'a ()` for lifetimes).
- **Module-attached `impl Dom { ... }` blocks (`emit/mod.rs::expand` +
  `emit/attached.rs` + `emit/macro_def.rs`)**: every `impl` block is matched, by name, against the
  `zenum` / `zstruct` declared in the same `program!` block; a target that
  matches nothing lowers to a spanned `compile_error!` and otherwise emits
  nothing. The items of all blocks targeting one domain are lowered in
  declaration order and appended inside that domain's `pub mod Dom`, after
  the uniform ABI:
  - `[pub] macro_rules!`: see `docs/kernel.md` §7 — a hidden `macro_rules!`
    re-imported under its surface name (`pub(crate) use ... as name`), and for
    `pub` additionally a hidden `#[macro_export]` macro
    `__du_t3_<Dom>_<name>_<hash>` re-exported as `#[doc(inline)] pub use ...
    as name`. The surface doc attributes ride the re-export (the hidden
    definition keeps only `#[doc(hidden)]`), so `cargo doc` documents
    `Dom::name!`.
  - Associated `zfn` / `zfn as Sig`: `analyze::desugar_associated`, then the
    ordinary `zfn` lowering under `Nesting::InDomain` (below).
  - Rust items: emitted verbatim with their attributes.
- **Pure IR + Lowering (`ir/` + `lower/`) and mechanical Cascade Emission (`emit/cascade/`)**:
  - `lower/` turns parsed `Zfn` and `DeclZfn` ASTs into pure IR structs
    (`CascadeSpec`, `PiImplSpec`, `PiSigSpec`, `MatchCaptureSpec`, `BlockSpec`,
    `CarrierSpec`) without touching token formatting; `emit/cascade/` and
    `emit/domain/pi.rs` then mechanically render those IR specs to Rust tokens.
  - `ScopeNesting` decides the scope imports and `__scope`/`__fn` forwarding
    aliases: `TopLevel` emits `use super::*; use super as __scope; use self as __fn;`;
    `InDomain { dom }` emits `use super::super::*; use super::super::Dom; use super::Name as Name; use super::super as __scope; use self as __fn;`;
    `Child` (`_match_k`, `_block_k`, `_struct_k`) emits
    `use super::__fn::*; use super::__scope; use super::__fn;`.
  - Every `match` (top-level parameter matches, expression scrutinees, and
    nested matches, in both `zfn` and `zfn as Sig`) lowers uniformly through
    `lower::match_::lower_match_core` into a `MatchCaptureSpec` rendered as
    `_match_k` (`DomainAsType`, unbounded `Arm*`, `Motive`, `Matcher`, plus
    `ImplCompute`/`Domain` for normal arms and omitted `ImplCompute`/`Domain`
    for `Ctor<...> => !` impossible arms).
  - `lower::precond` extracts return-bound calls into ordered `Precond` pins
    (`__Pre0`, `__Pre1`, ...) on `ImplCompute`/`Domain` and `CanCall`'s
    supertraits so body-internal calls stay hidden from `CanCall`.
  - `analyze::resolve_scrut` resolves a match's scrutinee type before
    lowering — the explicit `as ...` annotation, or the `Dom::AsTrait<...>`
    conjunct of a bare scrutinee variable's ambient bound (parameters, arm
    bindings, `let` bindings) when the annotation is omitted — and parses it
    once into a `ResolvedScrut`.
  - A compute block's tail is lowered with the captures and the `let` bindings
    as its ambient scope, then spelled twice: `Self::Name` inside the result
    body, the substituted right-hand sides in the `where`-clause. Every
    capture rides as a generic parameter of `Capture` / `ComputeBlock` with
    its own surface bound (`emit::render::ts_decls`), so unbounded and
    Rust-trait-bounded parameters are captured exactly like bounded ones.
    Ambient lifetimes mentioned by the block are captured first
    (`capture_lifetimes`), and `decls_with_lifetimes` / `life_phantoms` order
    them before type parameters and spell them `&'a ()` in `PhantomData`.
  - `_match_k::Motive` on an ATB-indexed domain gives each bound index
    a motive parameter carrying exactly the bound written on its binding
    (`Idx: Bound = Expr`), or none when the binding omits it (`Idx = Expr`).
    Nothing is inferred from the written value: the domain's own
    `Motive::type Idx` declaration is what checks the binding, so an index
    declared unbounded is bound unbounded too.
  - Each arm field in `_match_k::Matcher` is restated with the bound the
    domain's `Matcher` GAT declares for it (`analyze::arm_field_bound`). The one
    rewrite is the inverse of a legitimate narrowing: an arm may write
    `Head: Nat::AsTrait` for a field declared `TypeCheck<T>` when the
    scrutinee type fixes `T` to `Nat::AsType` (`List::AsTrait<Nat::AsType>`),
    and `Matcher` maps it back to `TypeCheck<Nat::AsType>` — recognized by
    `Nat::AsType` being a positional parameter **or an ATB-bound `Type` index
    value** (`Expr::AsTrait<T = Nat::AsType>`) of the scrutinee type. A field that the constructor
    itself bounds with another domain's `AsTrait` (`Fin::FZero<K: Nat::AsTrait>`)
    is restated verbatim, since its GAT forms `Nat::Succ<K>` and needs the
    bound itself. Token streams are compared token by token (`same_tokens`),
    never by their string form: `>>` may arrive as one joint pair or as two
    tokens, and identifier equality in `proc_macro` includes the span.
  - `emit::render::assoc_type_decl` renders an associated type declaration
    whose bound may be empty — `type Name: Bound;`, or the bare `type Name;`
    — and is the single renderer for the `zenum` index associated types, the
    compute-block `let` bounds, and the block result, so a dangling
    `type Name: ;` is never emitted.
  - Explicit `where` predicates (`user_obligs`) ride `InputArgs`, `InInput`,
    `InDomain`, `Carrier`, `CanCall`, `Call`, `Apply`, and every `ImplCompute`/
    `Domain` arm impl. `emit::oblig::normalize_where_pred` turns a bare kernel
    `AssertEq<L, R>` into `L: AssertEq<R>` (Rust `where` clauses need a
    subject) and rejects any other bare predicate. One
    `emit::oblig::user_where_obligs` entry point serves `zfn`, `zstruct`, and
    `decl zfn`.
  - `emit::meta` is the single writer of `__DTT_META` and the
    `Dtt::Meta::Interface` / `Dtt::IsDtt<Zfn>` markers on `InputArgs<...>`.
    Per-module `LowerCtx` state guarantees collision-free child module names
    (`_match_0`, `_match_1`, ..., `_block_0`, ..., `_struct_0`, ...).
  - Every emitted module opens with its `scope_imports` preamble so
    `du_t3::prelude::*` and sibling domains remain visible at any nesting depth.
    The surface attributes of a `zfn` (doc comments included) are placed on its
    module.
- **Self-contained lint allowances**: `emit::render::module_allow` stamps
  `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` onto
  every emitted module (`zenum`, `zstruct`, `decl zfn`, `zfn`, and `_match_k`).
  Lint levels are inherited lexically, so nested `formation` / `intro` / `elim`
  / `conv` / `_match_k` / `_block_k` / `_struct_k` submodules are covered
  too, and `du_t3::program!` blocks compile warning-free with no crate-level
  `#![allow(...)]` (rustc's `non_snake_case` also fires on module names such as
  `pub mod Nat`). Explicit scope/forwarding imports carry local
  `#[allow(unused_imports)]`, since a given function may not use all of them.
- **Empty block invariant**: `du_t3::program! {}` parses to `Ok(vec![])` and
  expands to an empty `TokenStream`.

---

## 7. Known Syntactic Boundaries

Because `du_t3::program!` performs no cross-item lookup beyond the intra-block
matching of `impl Dom` blocks:
- `Sig::Apply<...>` assumes `: Type` parameters precede the function term `F`,
  which precedes the term arguments (Type-first telescope convention).
- An inferred `match` scrutinee type must be a bare in-scope variable; a
  compound expression scrutinee must name `as Dom::AsTrait<...>`.
- Inline struct literals are recognized in expression positions (constructor
  and call arguments, `let` right-hand sides, literal fields, scrutinees).
  Runtime `fn` bodies of a struct literal are never entered.
- A `where` predicate must have a subject (`Subject: Bound`), except for the
  bare kernel judgement `AssertEq<L, R>`.
- An `impl Dom { ... }` block attaches only to a `zenum` / `zstruct` declared
  in the same `program!` block; a `decl zfn`, `zfn`, or a domain from another
  block or crate is rejected on the target name. The same applies in the other
  direction: an attached item lives in `Dom`'s namespace, so a sibling
  associated function is named through the domain (`Nat::Add::Call<...>`,
  never `Add::Call<...>` from inside another `impl Nat` function).
- `Self` exists only in the parameter list (as the receiver) and the body of
  an associated `zfn`; a top-level `zfn` that names `Self` is a spanned error.
- A refined receiver on an ATB-indexed domain (`Self<N = Nat::Succ<K>>`) works
  for projections, delegation, and direct `match Self` when impossible
  constructors are marked `Ctor<...> => !` (for example `TVec::Head` matching
  `Self` with `VNil<T> => !`). Otherwise, to match an indexed receiver with all
  constructors live, bind the index to the receiver's own projection —
  `match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N>`.
- Pass-through Rust items inside `impl Dom { ... }` are ordinary Rust: they
  declare their own generics and do not inherit the `impl` parameters.
- Every `convention.rs` constant must stay aligned with `crates/du-t3-core`
  and `crates/du-t3-driver`.
