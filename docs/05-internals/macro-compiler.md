# Macro & Builtins Compiler (`du-t3-macros` & `du-t3-builtins`)

`crates/du-t3-macros` (re-exported as `du_t3::program!`) and `crates/du-t3-builtins` (`builtin_nat_lit!`, `builtin_fin_lit!`) form the entire surface-syntax compiler of `du-t3`.

---

## 1. Design Principles

1. **Zero `syn`**: Both crates depend solely on `proc-macro2` and `quote`. A hand-rolled recursive-descent parser over `proc_macro2::TokenTree` keeps compile times fast, avoids `syn`'s Rust-expression grammar fighting DTT constructs (`?name` holes, `=> !` impossible arms, ATB `N: TNat::AsTrait = V::N` bindings, `impl Fn<...> as Sig<...>(...);`), and produces exact spanned `compile_error!` diagnostics.
2. **Untrusted translator**: `du-t3-macros` performs **no** type checking — it validates only surface syntax, scope/hole naming hygiene, and structural lowering invariants, leaving all soundness proofs to `rustc`.
3. **Zero hard dependency on `du-t3`**: `du-t3-macros` mints tokens relying on the user's `du_t3::setup!();` (`use ::du_t3::prelude::*;`). `du-t3` is only a `dev-dependency` for doctests.
4. **Self-contained lint allowances**: Every emitted top-level module carries `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` (from `emit::render::module_allow`), so user crates never need crate-level `#![allow(...)]`.
5. **Empty & error behavior**: Empty `du_t3::program! {}` emits an empty `TokenStream`; any parse, analysis, or lowering error short-circuits into a spanned `compile_error!`.

---

## 2. Seven-Stage Compiler Pipeline

```mermaid
flowchart TD
    in(["Input <code>TokenStream</code>"])
    parse["<code>tokens.rs</code> + <code>parse/</code> (9 modules)<br/>hand-rolled <code>TokenTree</code> cursor"]
    syntax["<code>syntax/</code> (6 modules)<br/>surface AST"]
    analyze["<code>analyze/</code> (9 modules)<br/>captures, telescopes, calls, scrutinee ATBs, inline lits, <code>Self</code> rewrite"]
    lower["<code>lower/</code> (8 modules)<br/><code>_match_k</code>, <code>_block_k</code>, <code>_struct_k</code>, <code>holes</code>, <code>pi</code>, <code>attach</code>"]
    ir["<code>ir/</code> (7 modules)<br/>normalized <code>Cascade</code> / <code>Match</code> / <code>Pi</code> / <code>Attach</code> specs"]
    emit["<code>emit/</code> (20+ modules)<br/><code>domain/{zenum,zstruct,pi}</code>, <code>cascade/</code>, <code>attach</code>, <code>macro_def</code>"]
    conv["<code>convention.rs</code><br/>pinned ABI vocabulary"]
    diag["<code>diagnostics.rs</code><br/>spanned <code>compile_error!</code>"]
    out(["Emitted Rust <code>TokenStream</code>"])

    in --> parse
    parse --> syntax
    parse -. "syntax error" .-> diag
    syntax --> analyze
    analyze --> lower
    syntax --> lower
    lower -. "hole / scope error" .-> diag
    lower --> ir
    ir --> emit
    conv -.-> lower
    conv -.-> emit
    emit --> out
    diag --> out
```

| Stage | Directory / Files | Responsibility |
|---|---|---|
| **Token utilities** | `tokens.rs` | Angle-bracket-aware comma splitting (`split_commas`), lifetime detection (`is_lifetime`), path application (`app`), balanced bracket scanning |
| **AST** | `syntax/{mod,domain,zfn,attached,attach,params}.rs` | Pure syntax trees for `Zenum`, `Zstruct`, `DeclZfn`, `Zfn`, `ImplBlock`, `Attach`, `Body`, `MatchArm`, `StructLit`, `Param`, `LifetimeParam` |
| **Parser** | `parse/{mod,cursor,common,domain,zfn,body,struct_lit,impl_block,rust_item}.rs` | Hand-rolled cursor over `Vec<TokenTree>` emitting spanned `diagnostics::Error` on syntax errors, rejected `zfn as Sig`, or malformed `where` clauses |
| **Analysis** | `analyze/{mod,capture,telescope,calls,scrut,ctor,receiver,rewrite,inline_lit}.rs` | Free-variable capture analysis, telescope splitting (`: Type` vs term params), `CanCall` precondition discovery (`collect_calls`), scrutinee inference + cross-crate GADT arm-field ATB stripping (`strip_capture_atbs` / `astrait_conjunct`), `Self` → `__Self` rewriting, inline `StructLit` hoisting |
| **Lowering** | `lower/{mod,body,match_,carrier,precond,pi,attach,holes}.rs` | Lowers `Body` trees into `ir::Cascade`, extracts `?name` holes (rejecting anonymous `?`, keywords, and `r#`-normalized per-`zfn` duplicates), lowers `decl zfn` into `PiSigSpec`, lowers `impl ... as Sig;` into hashed `AttachSpec` |
| **IR** | `ir/{mod,common,cascade,match_,carrier,pi,attach}.rs` | Normalized intermediate specs decoupled from raw surface parsing |
| **Emission** | `emit/{mod,render,oblig,attached,macro_def,attach}.rs`, `emit/domain/{mod,formation,pi,zenum/*,zstruct/*}.rs`, `emit/cascade/{mod,carrier,match_,traits}.rs` | Mints final Rust modules, `{formation, intro, elim, conv}` ABIs, `Dtt::Expr` tags, stateful `zenum` `pub fn new`, verbatim `zstruct` GATs/defaults, `AsDynTrait`, `holes::<name>`, `adapters::pi_<hash>`, and `module_allow` |
| **ABI pinning** | `convention.rs` | Single source of truth for every fixed ABI identifier (`__DttExprKind`, `__DttEvalOut`, `AsType`, `AsTrait`, `AsTerm`, `CanCall`, `ReturnCheck`, `ArmCheck`, `holes`, `adapters`, …) |
| **Diagnostics** | `diagnostics.rs` | `Error { span, msg }` lowering to `quote_spanned! { span => compile_error!(#msg); }` |

---

## 3. Formal Surface Grammar (`du_t3::program!`)

```ebnf
Program       := Item*
Item          := Attrs ( Zenum | Zstruct | DeclZfn | Zfn | ImplBlock | Attach )

Zenum         := "zenum" Ident Generics? IndexSpec? "{" CtorList "}"
IndexSpec     := ":" "<" ParamList ">" "->" "Type"
CtorList      := ( Attrs Ident Generics? CtorFields? ( "=>" Expr )? "," )*
CtorFields    := "{" ( Attrs Ident ":" RustTy "," )* "}"

Zstruct       := "zstruct" Ident Generics? WhereClause? "{" StructItem* "}"
StructItem    := Attrs (
                   "type" Ident Generics? ( ":" Bound )? WhereClause? ( "=" Expr )? ";"
                 | "const" Ident ":" RustTy ( "=" RustExpr )? ";"
                 | "fn" Ident RustFnSig ( ";" | Block )
                 )

DeclZfn       := "decl" "zfn" Ident Generics? ":" Bound WhereClause? ";"
Zfn           := "zfn" Ident Generics ":" Bound WhereClause? "{" UseItem* Body "}"
UseItem       := "use" RustUseTree ";"

ImplBlock     := "impl" Generics? Ident AngleArgs? "{" ImplItem* "}"
ImplItem      := Attrs ( "pub"? "macro_rules" "!" Ident "{" TokenTree* "}"
                       | Zfn
                       | RustItem )

Attach        := "impl" Generics? ( Ident "=" )? Path AngleArgs?
                 "as" Path SigTypeBindings? "(" TermBindings ")" WhereClause? ";"
SigTypeBindings := "<" ( Lifetime | Ident "=" Expr )*, ">"
TermBindings    := ( Ident ( "=" Ident )? )*,

Generics      := "<" ( LifetimeParam | Param )*, ">"
LifetimeParam := Lifetime ( ":" Lifetime ( "+" Lifetime )* )?
Param         := "Self" | Ident ( ":" Bound )?
WhereClause   := "where" ( Expr ":" Bound )*,

Body          := Block | Match | StructLit | Expr
Block         := "{" LetStmt* Body "}"
LetStmt       := "let" Ident ":" Bound "=" Body ";"

Match         := "match" Expr ( "as" Bound )? "{" MatchArm* "}"
MatchArm      := Path Generics? "=>" ( "!" | Body ) ","

StructLit     := Path AngleArgs? "{" StructLitItem* "}"
StructLitItem := "type" Ident Generics? WhereClause? "=" Body ";"
               | "const" Ident ":" RustTy "=" RustExpr ";"
               | "fn" Ident RustFnSig Block

Hole          := "?" Ident   (* non-keyword, unique per zfn after normalizing r# *)
```

---

## 4. Lowering & Desugarings (`analyze/` & `lower/`)

### 4.1 Match Cascades (`_match_k`) & Cross-Crate GADT Arm-Field ATB Refinement

Every `match` lowers into a nested child module `pub mod _match_k`:
- `analyze/capture.rs` computes the minimal set of ambient lifetimes, parameters, `let`-bound variables, and scrutinee ATB indices captured by the match.
- Emits `MatchAsType` (`InternalType`), `Motive` (`Motive<Dom>`), `Matcher<Caps...>` (`Matcher<Dom, Motive>`), and one `Arm{Ctor}<Caps..., Fields...>` (`MatchArm<Dom, Motive, Matcher>`) per constructor.
- Impossible arms (`=> !`) emit `InferType<Type = MatchAsType>` (keeping `Dom::Matcher` exhaustive) while omitting `Eval` and `ArmCheck`.
- **Cross-crate GADT arm-field ATB & compound narrowing (`analyze/scrut.rs`)**: When a match arm narrows a constructor field with a bound referencing an ambient capture (like `Tail: TVec::AsTrait<ColSpec::AsType, N = K>`) or adds a compound lifetime/trait bound (like `Head: ColSpec::AsTrait + 'static`):
  - `astrait_conjunct` isolates the `Dom::AsTrait` conjunct for `TypeCheck<Dom::AsType>` narrowing on `impl Dom::Matcher`.
  - `strip_capture_atbs` strips only ATB equalities whose RHS references an ambient (non-shadowed) capture from the `impl Dom::Matcher` GAT parameter bound (avoiding `E0276` stricter-than-trait errors on cross-crate `Matcher` impls), while **preserving the full user-written bound** on `Arm{Ctor}`'s `Input`/`Eval`/`ArmCheck` impls!

### 4.2 Compute Blocks (`_block_k`) & Inline Struct Literals (`_struct_k`)

- **Compute blocks**: emit `LocalCapture<Caps...>` (`Dtt::ExprKind::Block<__fn::AsTerm>`) implementing `ComputeBlock: Dtt::ComputeBlock` with one associated type per `let` binding (`type X: Bound = E;`) plus `type __Return = Tail;`. Sequential `let`s reference earlier `let`s via `Self::X`, and a tail `match` can infer its scrutinee type directly from an earlier `let`'s bound.
- **Inline struct literals**: `analyze/inline_lit.rs` hoists inline `Dom::AsTrait<Args...> { ... }` expressions (even when nested inside calls or constructors) into `pub mod _struct_k` with `Carrier<Caps...>` (`Dtt::ExprKind::StructCarrier<Dom::AsType<Args...>>`) implementing `Dom::Interface<Args...>`, evaluating to `Dom::Data<Args..., _struct_k::Carrier<Caps...>>`.

### 4.3 Named Typed Holes (`lower/holes.rs`)

Scans every expression position in a `zfn`:
1. Rejects anonymous `?`, Rust keywords (`?type`, `?match`, …), and per-`zfn` duplicates (`r#` normalized).
2. Emits `<zfn>::holes::<name>::Hole<Caps...>` carrying `Dtt::ExprKind::Hole<__fn::AsTerm, EnclosingCarrier>`, where `EnclosingCarrier` is the exact innermost `IsHoleEnclosingKind` carrier (`ZfnApp`, `MatchArm`, `Matcher`, `Block`, or `StructCarrier`).
3. Intentionally omits `Eval` and `InferType` so plain `rustc` rejects unfinished holes with `E0277`.

### 4.4 Ad-Hoc Pi Attachments (`lower/attach.rs`)

Each `impl<Params...> [Handle =] Zfn<Args...> as Sig<TypeCell = Expr>(TermCell = Param) [where ...];` lowers into `adapters::pi_<hash>` (deterministic FNV hash):
- Mints `pub mod Handle { pub struct AsTerm; }` (`Dtt::ExprKind::Zfn`) if a named handle is given.
- Emits `Adapter<Params...>` (`Dtt::ExprKind::PiAdapter<Sig::AsType<...>, Fn::AsTerm>`) implementing `Sig::Input`, `Eval` (delegating to `Zfn::App<Args...>`), and `Sig::ReturnCheck` (verifying the codomain at definition time).
- Implements `Sig::Interface<TypeBindings...>` on `Handle::AsTerm`.
- Rejects projection-only parameters that `rustc` could not unify with any `Input` cell (`attach_projection_only_param.rs`).

---

## 5. Exact Emitted Rust ABI (`emit/`)

- **`zenum`** (`emit/domain/zenum/`): emits `{formation, intro, elim, conv}` + `AsTrait` blanket impl + same-block `impl Dom` items. Constructors without `{ ... }` emit ZST structs; **stateful constructors** with `{ field: Ty, ... }` emit named-field `pub struct`s with `pub` user fields, a private `_dtt_phantom: PhantomData<...>`, and a plain **`pub fn new(fields...) -> Self`** constructor.
- **`zstruct`** (`emit/domain/zstruct/`): emits `{formation, intro, elim, conv}`, `Interface: Dtt::Interface` (preserving verbatim GATs, optional bounds, default `const`s, and default `fn` bodies), transparent `Data<..., I>` (`new`/`into_inner`/`as_inner`/`as_inner_mut`/`Deref`/`DerefMut`), `AsTrait`, automatic object-safe `AsDynTrait`, and top-level projection aliases `Dom::Field<..., C>` for every non-GAT `type` item.
- **`decl zfn`** (`emit/domain/pi.rs`): emits `{formation, intro, elim, conv}`, 0-generic `Input<'a...>` & `ReturnCheck<'a...>: Dtt::ReturnCheck`, `Interface: Dtt::Interface`, `Lambda`, `ApplyAsType`/`ApplyMotive`/`ApplyMatcher`, `App`, `CanCall: Dtt::CanCall`, and `Call`.
- **`zfn`** (`emit/cascade/`): emits `AsTerm`, `App` (plus conditional `impl Type for App` when `RetBound` is `Type`), `_ReturnCheck: Dtt::ReturnCheck`, `CanCall: Dtt::CanCall`, `Call`, and nested child modules `_match_k`, `_block_k`, `_struct_k`, and `holes::<name>`.

---

## 6. Builtins (`du-t3-builtins`) & Domain-Attached Macros

`crates/du-t3-builtins` (`proc-macro2` + `quote`, zero `syn`) provides two literal expanders re-exported by `du-t3`:

1. **`builtin_nat_lit!(n, ZeroPath, SuccPath)`**: expands unsuffixed non-negative integer `n` (`0..=256`, decimal / `0x` / `0o` / `0b` / `_`) into `n` nested `SuccPath` layers around `ZeroPath`. Automatically unwraps `Delimiter::None` opaque macro groups (`$n:literal`) and enforces `MAX_LITERAL = 256`.
2. **`builtin_fin_lit!(i below n, FZeroPath, FSuccPath, ZeroPath, SuccPath)`**: expands `i below n` into `i` layers of `FSuccPath` around `FZeroPath<(n - i - 1) layers of SuccPath around ZeroPath>`, rejecting `i >= n` or values `> 256` with a spanned `compile_error!`.
3. **Cross-crate `pub macro_rules!` (`emit/macro_def.rs`)**: private `macro_rules!` stay inside `pub mod Dom`; `pub macro_rules! name` emits `#[doc(hidden)] #[macro_export] macro_rules! __du_t3_<Dom>_<name>_<hash>` at the enclosing item level and re-exports it inside `pub mod Dom` as `pub use $crate::__du_t3_<Dom>_<name>_<hash> as name;`, keeping `$crate`-relative calls collision-free across crates.
