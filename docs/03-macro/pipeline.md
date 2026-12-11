# End-to-End Macro Compiler Pipeline

`du_t3::program!` compiles an input `TokenStream` through a clean, strictly layered pipeline with zero backwards imports:

```mermaid
flowchart TD
    in(["Input <code>TokenStream</code>"])
    parse["<code>tokens.rs</code> + <code>parse/</code> (9 modules)<br/>hand-rolled <code>TokenTree</code> cursor"]
    syntax["<code>syntax/</code> (6 modules)<br/>surface AST"]
    analyze["<code>analyze/</code> (9 modules)<br/>captures, telescopes, calls, inline lits, <code>Self</code> rewrite"]
    lower["<code>lower/</code> (8 modules)<br/><code>_match_k</code>, <code>_block_k</code>, <code>_struct_k</code>, <code>holes</code>, <code>pi</code>, <code>attach</code>"]
    ir["<code>ir/</code> (7 modules)<br/>normalized <code>Cascade</code> / <code>Match</code> / <code>Pi</code> / <code>Attach</code> specs"]
    emit["<code>emit/</code> (20 modules)<br/><code>domain/{zenum,zstruct,pi}</code>, <code>cascade/</code>, <code>attach</code>, <code>macro_def</code>"]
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

---

## Stage-by-Stage Responsibilities

| Stage | Directory / Files | Responsibility |
|---|---|---|
| **Token utilities** | `tokens.rs` | Angle-bracket-aware comma splitting (`split_commas`), lifetime detection (`is_lifetime`), path application (`app`), balanced bracket scanning |
| **AST** | `syntax/{mod,domain,zfn,attached,attach,params}.rs` | Pure syntax trees for `Zenum`, `Zstruct`, `DeclZfn`, `Zfn`, `ImplBlock`, `Attach`, `Body`, `MatchArm`, `StructLit`, `Param`, `LifetimeParam` |
| **Parser** | `parse/{mod,cursor,common,domain,zfn,body,struct_lit,impl_block,rust_item}.rs` | Hand-rolled cursor over `Vec<TokenTree>` emitting spanned `diagnostics::Error` (`compile_error!`) on syntax errors, rejected `zfn as Sig`, or malformed `where` clauses |
| **Analysis** | `analyze/{mod,capture,telescope,calls,scrut,ctor,receiver,rewrite,inline_lit}.rs` | Free-variable capture analysis, telescope splitting (`: Type` vs term params), `CanCall` precondition discovery (`collect_calls`), scrutinee type inference from ambient bindings, `Self` → `__Self` receiver rewriting, inline `StructLit` extraction |
| **Lowering** | `lower/{mod,body,match_,carrier,precond,pi,attach,holes}.rs` | Lowers `Body` trees into `ir::Cascade`, extracts `?name` named typed holes (rejecting anonymous `?`, Rust keywords, and per-`zfn` duplicates with `r#` normalization), lowers `decl zfn` into `PiSigSpec`, lowers `impl ... as Sig;` into hashed `AttachSpec` |
| **IR** | `ir/{mod,common,cascade,match_,carrier,pi,attach}.rs` | Normalized intermediate specs decoupled from raw surface parsing |
| **Emission** | `emit/{mod,render,oblig,attached,macro_def,attach}.rs`, `emit/domain/{mod,formation,pi,zenum/*,zstruct/*}.rs`, `emit/cascade/{mod,carrier,match_,traits}.rs` | Mints final Rust modules, `{formation, intro, elim, conv}` ABIs, `Dtt::Expr` kind tags, `AsDynTrait`, `holes::<name>`, `adapters::pi_<hash>`, and `module_allow` lint attributes |
| **ABI pinning** | `convention.rs` | Single source of truth for every fixed ABI identifier (`__DttExprKind`, `__DttEvalOut`, `AsType`, `AsTrait`, `AsTerm`, `CanCall`, `ReturnCheck`, `ArmCheck`, `holes`, `adapters`, …) |
| **Diagnostics** | `diagnostics.rs` | `Error { span, msg }` lowering to `quote_spanned! { span => compile_error!(#msg); }` |

---

## Empty & Error Behavior

- **Empty `du_t3::program! {}`** produces an empty `TokenStream` (zero items, zero warnings).
- **Any parse, analysis, or lowering error** short-circuits cleanly into a spanned `compile_error!(...)` pointing directly at the offending token.
