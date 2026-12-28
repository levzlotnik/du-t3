# Macro & Builtins Compiler (`du-t3-macros` & `du-t3-builtins`)

`crates/du-t3-macros` (re-exported as `du_t3::program!`) and `crates/du-t3-builtins` (12 literal expander proc-macros) form the entire surface-syntax compiler of `du-t3`, lowering into the MLTT + NbE `{formation, intro, elim, conv}` + `{Term, Expr, Value}` Rust trait ABI checked directly by rustc's trait solver.

---

## 1. Design Principles

1. **Zero `syn`**: Both crates depend solely on `proc-macro2` and `quote`. A hand-rolled recursive-descent parser over `proc_macro2::TokenTree` keeps compile times fast, avoids `syn`'s Rust-expression grammar fighting DTT constructs (`?name` holes, `=> !` impossible arms, ATB `N: TNat::Value = V::N` bindings, `impl zfn Sig { ... } for Target;` attachments, kind-tagged `use ... is <kind>;` / `extern ... is <kind>;`), and produces exact spanned `compile_error!` diagnostics.
2. **Untrusted translator**: `du-t3-macros` performs **no** type checking — it validates only surface syntax, scope/hole naming hygiene, and structural lowering invariants, leaving all soundness proofs to `rustc`.
3. **Zero hard dependency on `du-t3`**: `du-t3-macros` mints tokens relying on the user's `du_t3::setup!();` (`use ::du_t3::prelude::*;`). `du-t3` is only a `dev-dependency` for doctests.
4. **Self-contained lint allowances**: Every emitted top-level module carries `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` (from `emit::render::module_allow`), so user crates never need crate-level `#![allow(...)]`.
5. **Pure-`rustc` diagnostics**: every emitted computation judgement (`Fn__CanCall`, `Arm*__CanCall`, `_Let_d`, `Block__CanCall`, `App__CanCall`, `_ReturnCheck`, `ArmCheck`, domain `Term`/`Expr`/`Value`, seals) carries a `#[diagnostic::on_unimplemented]` message/label/note rendered by stock `rustc` — and every diagnostic this crate itself raises goes through `quote_spanned!` so spans point at the exact surface token.
6. **Empty & error behavior**: Empty `du_t3::program! {}` emits an empty `TokenStream`; any parse, analysis, or lowering error short-circuits into a spanned `compile_error!`.

---

## 2. The Exact Compiler Pipeline

`lib.rs` pins the flow: `TokenStream ──parse──▶ syntax ──analyze/lower──▶ ir ──emit──▶ TokenStream`, with `tokens.rs` supplying lexical utilities, `convention.rs` pinning the ABI vocabulary, and `diagnostics.rs` emitting spanned `compile_error!` items:

```mermaid
flowchart TD
    in(["Input <code>TokenStream</code>"])
    tok["<code>tokens.rs</code><br/>angle-aware comma splitting, lifetime detection,<br/>path application, group rewriting, bracket scanning"]
    parse["<code>parse/</code> (10 modules)<br/>hand-rolled <code>TokenTree</code> cursor"]
    syntax["<code>syntax/</code> (7 modules)<br/>surface AST incl. kind-tagged <code>use</code> / <code>extern</code>"]
    analyze["<code>analyze/</code> (11 modules)<br/>bounds, cancall, capture, ctor, inline_lit,<br/>receiver, recursion, rewrite, scrut, telescope"]
    lower["<code>lower/</code> (9 modules)<br/>body, carrier, holes, match_, match_arm,<br/>match_atb, pi_motive, ret"]
    ir["<code>ir/</code> (6 modules)<br/>carrier, cascade, common, match_, pi_motive"]
    emit["<code>emit/</code> (domain + cascade + top-level)<br/>MLTT + NbE ABI token minting"]
    conv["<code>convention.rs</code><br/>pinned ABI vocabulary"]
    diag["<code>diagnostics.rs</code><br/>spanned <code>compile_error!</code>"]
    out(["Emitted Rust <code>TokenStream</code>"])

    in --> tok --> parse
    parse --> syntax
    parse -. "syntax error" .-> diag
    syntax --> analyze
    syntax --> lower
    analyze --> lower
    lower --> ir
    ir --> emit
    conv -.-> analyze
    conv -.-> lower
    conv -.-> emit
    emit --> out
    diag --> out
```

| Stage | Directory / Files | Responsibility |
|---|---|---|
| **Token utilities** | `tokens.rs` | Angle-bracket-aware comma splitting (`split_commas`, `split_top_level`), lifetime detection (`is_lifetime`), path application (`app`, `path_ts`, `leading_path`, `angle_end`), group walking/rewriting (`rewrite_groups`, `GroupMode`, `Step`), balanced bracket scanning, `same_tokens`, `single_ident`, `first_span` |
| **Parser** | `parse/{mod,cursor,common,domain,zfn,body,struct_lit,impl_block,rust_fn,rust_item,use_item}.rs` | Hand-rolled cursor over `Vec<TokenTree>` emitting spanned `diagnostics::Error` on syntax errors, malformed `where` clauses, empty bounds |
| **AST** | `syntax/{mod,domain,zfn,attached,attach,params,use_item}.rs` | Pure syntax trees for `Zenum`, `Zstruct`, `DeclZfn` (with `{ TArgs }` / `: <Indices>` / `-> Ret`), `Zfn`, `ImplBlock`, `Attach`, `Body`, `MatchArm`, `StructLit`, `Param`, `LifetimeParam`, and kind-tagged `UseItem`/`ExternItem`/`UseLeaf`/`UseKind` |
| **Analysis** | `analyze/{mod,bounds,cancall,capture,ctor,inline_lit,receiver,recursion,rewrite,rust_rewrite,scrut,telescope}.rs` | The 4-mode bound translator + 3-rule convention (`bounds`), canonical `__CanCall`/`__LocalEval` expression lowering for the `Dtt::Evaluator` ABI (`cancall`: `needs_eval_bridge`, `bridge_param_arg`, `lower_cancall_expr`), transitive capture closure (`capture`), `zenum` constructor view extraction (`ctor`), inline struct-literal recognition (`inline_lit`), `Self` receiver desugaring (`receiver`), `RecStrategy` classification + recursor-first rewriting (`recursion`), `let`/`Self`/index substitution (`rewrite`), regular Rust `fn`/`impl` rewriting (`rust_rewrite`), scrutinee resolution + arm-field bound mapping (`scrut`), telescope splitting (`telescope`) |
| **Lowering** | `lower/{mod,body,carrier,holes,match_,match_arm,match_atb,pi_motive,ret}.rs` | Builds the same-block `DomainIndexTable` (`build_domain_index_table`) and lowers standalone/associated `zfn`s into `ir::CascadeSpec`: body lowering with recursor-first rewriting (`body`), `_block_k` topological-frontier `let` layering + `_struct_k` carriers (`carrier`), named `?name` holes (`holes`), `_match_k` capture modules (`match_`), per-arm lowering (`match_arm`), scrutinee ATB checks + same-block index unification (`match_atb`), `_pi_motive` synthesis (`pi_motive`), return specs / `__LocalEval` index predicates / canonical return bounds (`ret`) |
| **IR** | `ir/{mod,carrier,cascade,common,match_,pi_motive}.rs` | Normalized intermediate specs decoupled from raw surface parsing: `BlockSpec`/`CarrierSpec`/`LetBinding` (with `layer: Option<usize>`), `CascadeSpec`/`CascadeBody`/`ChildMod`/`HoleSpec`/`RetSpec`/`RetKind`, `DomainIndexTable`/`Telescope`/`ScopeNesting`, `MatchCaptureSpec`/`ArmSpec`/`ArmBody`/`MatchKind`/`MatchAsTypeNf`/`ScrutAtbCheck`, `PiMotiveSpec`/`PiArmSpec` |
| **Emission — domains** | `emit/domain/{mod,formation,pi}.rs`, `emit/domain/zenum/{mod,ctor,elim,below}.rs`, `emit/domain/zstruct/{mod,items,data,elim,dyn_trait}.rs` | `zenum`/`zstruct`/`decl zfn` ABIs (detailed in §7) |
| **Emission — cascades** | `emit/cascade/{mod,carrier,match_,match_carrier,match_large,pi_motive,traits}.rs` | Bare `pub struct Fn<...>` + hidden `__du_t3_compute_<Fn>` (`mod`), `_block_k`/`_struct_k` (`carrier`), `_match_k` across all four `MatchKind`s (`match_`), `Arm*__CanCall` + nested `Match` carriers (`match_carrier`), large-elimination/`MatchAsType`/scrutinee-ATB helpers (`match_large`), `_pi_motive` + `OuterMatcher` (`pi_motive`), scope forwarding + ABI ident minting (`traits`) |
| **Emission — top level** | `emit/{mod,attach,attached,macro_def,oblig,render}.rs` | Item dispatch + kind-tagged `use` / `extern` handling (`mod`), `impl zfn ... for Target;` with locality check (`attach`), `impl zenum\|zstruct Dom { ... }` attached items (`attached`), regular Rust `fn`/`impl` rewriting (`analyze/rust_rewrite.rs`), `[pub] macro_rules!` hidden-name lowering (`macro_def`), explicit `where` predicate validation/translation (`oblig`), shared token renderers + `module_allow` (`render`) |
| **ABI pinning** | `convention.rs` | Single source of truth for every fixed ABI identifier (`__DttExprKind`, `__NF`, `Normalizes`, `OfType`, `__CanCall`, `__LocalEval`, `__Dtt_Out`, `__Dtt_Arm_Out`, `__Dtt_Block_Out`, `__Dtt_Match_Out`, `__Lambda`, `__Arg_`, `__ApplyWhere`, `__PiInterface`, `Apply`, `App`, `Lambda`, `Term`, `Expr`, `Value`, `Intro`, `Elim`, `Gate`, `AsType`, `AsTerm`, `MatchAsType`, `ArmCheck`, `Input`, `__scope`, `__fn`, `__Self`, `__du_t3_compute_`, `__du_t3_`, `holes`, `Hole`) |
| **Diagnostics** | `diagnostics.rs` | `Error { span, msg }` lowering to `quote_spanned! { span => compile_error!(#msg); }` |

---

## 3. Formal Surface Grammar (`du_t3::program!`)

```ebnf
Program       := Item*
Item          := Attrs ( Use | Extern | Zenum | Zstruct | DeclZfn | Zfn | ImplBlock | Attach | RustFn | RustImpl )

Use           := "pub"? "use" UseTree ";"      (* qualified path required; `as _` forbidden *)
Extern        := "extern" ExternTree ";"       (* `zfn`|`zstruct`|`decl zfn` only; `pub`/`as` forbidden *)
UseKind       := "zfn" | "ctor" | "zenum" | "zstruct" | "decl" "zfn"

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

DeclZfn       := "decl" "zfn" Ident "{" ( LifetimeParam | Param )*, "}"
                 ( ":" "<" Param*, ">" )? "<" Param+, ">" "->" Ret WhereClause? ";"

Zfn           := "zfn" Ident Generics ":" Bound WhereClause? "{" UseItem* Body "}"
UseItem       := "use" RustUseTree ";"

ImplBlock     := "impl" Generics? ( "zenum" | "zstruct" ) Ident AngleArgs? "{" ImplItem* "}"
ImplItem      := Attrs ( "pub"? "macro_rules" "!" Ident "{" TokenTree* "}"
                       | Zfn
                       | RustItem )

Attach        := "impl" Generics? "zfn" Path SigTArgs
                 ( ":" "<" SigIdxBindings ">" )? ( "<" AttachIArgs ">" )?
                 "for" TargetExpr WhereClause? ";"
SigTArgs      := "{" ( ( Ident "=" )? Expr )*, "}"
SigIdxBindings:= ( Ident "=" Expr )*,
AttachIArgs   := Ident+,

RustFn        := RustVis? RustFnMod* "fn" RustFnHeader Block   (* rewritten inside program! *)
RustImpl      := "unsafe"? "impl" RustImplHeader Block         (* untagged; rewritten inside program! *)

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

## 4. Bound Translation & Color Rules (`analyze/bounds.rs`)

`translate_bound` walks `+`-conjuncts under one of four `BoundMode`s:

- **`Weak`** (Rule 1 + Rule 3): `Dom::Value` → `Dom::Term`, `OfType<T>` → `InferType<Type: IsDefEq<T>>`, and plain-Rust conjuncts are stripped when paired with `OfType<...::AsType>` (`Eval<X>` need not preserve arbitrary Rust traits).
- **`Verbatim`** (Rule 2): preserves the written judgement (`Value`/`Expr`/`Term`) and copies all non-DTT conjuncts verbatim.
- **`Canonical`**: `Dom::Value` / `Dom::Expr` → `Dom::Value` (evaluated normal-form positions: constructors, matchers, `__CanCall`, and positional domain parameters); sibling `IsDefEq<...>` conjuncts are stripped because they collide with `Value`'s `HasEval<__NF = Self>` (`E0284`).
- **`RawValue`**: `Dom::Value` → `Dom::Expr` (normalizable expression positions such as `zfn` `HasEval` impls); indexed `Expr` positions gain the `flip_value_eq` shape `__NF: Dom::Value<P, I: IsDefEq<E>>`.

`analyze/cancall.rs` then bridges each `Expr`-colored parameter to its `Value` argument (`Eval<name>` when the bound implies `HasEval`, bare `name` when already `Value`), and `lower_cancall_expr` rewrites call expressions into `Dtt::Evaluator: Fn__CanCall<...>` obligations (Axis A/D of the `#15` ABI, see [foundations.md](foundations.md)).

---

## 5. Recursor-First Recursion (`analyze/recursion.rs`)

`classify_top_match` maps every top-level parameter-`match` `zfn` to exactly one of **four** strategies:

| `RecStrategy` | When selected | Emitted eliminator | Self-calls / Evaluation | Termination enforcement |
|---|---|---|---|---|
| **`None`** | 0 self-calls | `Dom::Elim::Rec<Matcher>` (or `large::Elim`) | 0 self-calls (`IH_*` untouched — O(1) for `Pred`/`Head`/`Tail`) | Trivial |
| **`PureIh`** | Fixed extra args, depth `== 1` | `Dom::Elim::Rec<Matcher>` (`Large` or `Small`) | `Large`: `IH_K::__DttUnwrap` (0 self-calls). `Small`: keeps `Fn__CanCall<Child, ...>` so 1-step symbolic index reduction (`Add<Succ<K>, M> ↦ Succ<Add<K, M>>`) succeeds for generic `K` under `ParamEnv` `Dtt::Evaluator: Add__CanCall<K, M>`. | Statically verified 1-step structural descent |
| **`PiMotive`** | Changing extra args, depth `== 1` | `Dom::Elim::Rec<OuterMatcher>` with synthesized `pub mod _pi_motive` | **0 self-calls** (`Fn<Child, NewArgs...>` → `__fn::_pi_motive::App<Fixed..., IH_Child, NewArgs...>`) | By construction (`Elim::Rec` feeds `IH_Child` of Pi type) |
| **`BelowBRec`** | Depth `>= 2` **OR** any non-structural arg | `Dom::Elim::Rec<Dom::below::BRecMatcher<StepImpl>>` (`SmallBelow` / `LargeBelow`) | Structural depth `>= 2` → `Dtt::BelowPairProj` chain (`SmallBelow` evaluates via `Fn__CanCall` for cross-crate compositionality); bad arg → `<__Below as Dtt::BelowLookup<BadArg>>::Ans` | By construction; **non-structural traps fail at definition time with `E0277`!** |

`RecContext` threads the active strategy, scrutinee position/domain/indices, `raw_ih_type` (when `Eval<MatchAsType> == ret_as_type`, raw `IH` / `BelowPairProj::Fst` pass through with zero double `Eval`), the enclosing `MatchKind`, and per-arm `DescentEntry` bindings (pattern-bound sub-terms, their `IH_<f>`/`B_<f>` roots, Lean-style right-associated `Dtt::BelowPair` step paths, and destructuring state). `rewrite_structural_self_calls` rewrites every qualifying self-call into its recursor form, so recursor-first functions emit **zero self-calls**.

---

## 6. Match Cascades (`_match_k`) & the Four `MatchKind`s

`lower/match_.rs` + `lower/match_arm.rs` + `lower/match_atb.rs` lower top-level, nested, and expression-scrutinee `match`es into `MatchCaptureSpec` (`_match_k`) modules with capture stripping, arm-level bound restoration, same-block index unification, synthetic `ArmCheck::__RetIdx_<Idx>` non-vacuous return-index checking, `=> !` impossible arms, and definition-time scrutinee ATB checks. `emit/cascade/match_.rs` renders all four kinds:

- **`Small`**: stripped `Input` (`Dtt::MatchInput`), `ArmCheck` with synthetic `__RetIdx_<Idx>`, `MatchAsType` (`Dtt::ExprKind::InternalType`, evaluating to `RetAsType` when non-indexed), `Motive` (`Dtt::SmallMotive`), `Matcher` (`Dtt::SmallMatcher`); computing arms emit `Arm<Ctor>__CanCall<...>: Dtt::CanCompute` + `HasEval` + `ArmCheck` (`emit/cascade/match_carrier.rs`).
- **`SmallBelow`**: Lean-exact `Dom::below::{MotiveFamily, BRecStep, BRecMatcher}` + `Dtt::BelowPairProj` projections.
- **`Large`**: direct `Dom::elim::large::{DefaultMotive, Matcher, SortWrap}` with `LargeInfer<SortBump>` arms (`emit/cascade/match_large.rs`), giving unconditional `impl Type` on the `zfn` expression.
- **`LargeBelow`**: `Dom::below::BRecStep` with `Motive = large::SortBump` and `LargeInfer<SortBump>` arms (plus nested `LargeBelow` matchers).

Impossible arms (`=> !`) emit `Arm*` + `Expr` + `InferType` + `Input` with **no `Normalizes` and no `ArmCheck`** (keeping the domain `Matcher` exhaustive while never evaluating the branch). Nested `match` expressions emit `_match_k::{Match, Match__CanCall, Match__LocalEval}` carriers tagged `Dtt::ExprKind::Match<__fn::AsTerm>`.

---

## 7. Emitted Rust ABI (`emit/`)

- **`zenum`** (`emit/domain/zenum/`): emits the uniform `formation` submodule (seal + blanket `Gate` + `Expr`/`HasEval`-normalizing `AsType` + `Type`), `intro::{Intro, Ctors}`, `elim::{small, large}::{Motive, Matcher, Elim}`, `conv`, and the blanket `Term`/`Expr`/`Value` NbE judgements. Constructors (`ctor.rs`) get unbounded `struct` & `Dtt::Expr`, weakened `InferType` & `Intro`, deep-NbE `HasEval` (normalizing `OfType<T>` and `Dom::Value` fields componentwise), canonical-only `seal::Sealed`, no-op `Ctor__CanCall: Dtt::CanCompute` markers, and `Ctor__Lambda` tokens. Stateful constructors with `{ field: Ty, ... }` emit named-field `pub struct`s with a plain `pub fn new(fields...) -> Self`. Recursive domains additionally emit `pub mod below` (`below.rs`).
- **`zstruct`** (`emit/domain/zstruct/`): `intro::Interface: Dtt::Interface` weakens 0-generic `type` fields (`OfType<A>` → `InferType<Type: IsDefEq<A>>`, `Dom::Value` → `Dom::Term`) so inline struct literals need zero `where` clauses (`items.rs`); the stateful unbounded `Data` carrier (`data.rs`) implements `InferType` + `Intro` for unbounded `I`, `Elim` for weak `I: Interface`, and `HasEval`/`Sealed`/`Value` for ATB-strengthened `I: Interface<Field: ExprBound>`, with `new`/`into_inner`/accessors/`Deref`/`DerefMut`; both `elim::{small, large}` eliminators (`elim.rs`); auto-emitted object-safe `AsDynTrait` with a blanket impl for every `Value` point (`dyn_trait.rs`); nominal projection structs for DTT `::Value` fields and type-alias projections for generic / non-`Value` fields.
- **`decl zfn`** (`emit/domain/pi.rs`): emits `formation::{AsType, Gate}`, `intro::{__Arg_k, __ApplyWhere, Interface, Intro, Lambda}`, `Value::__PiInterface`, `Term`, `Expr`, `App`, `App__CanCall`, `App__LocalEval`, and `HasEval` (the full `#10` ABI documented in [foundations.md](foundations.md)).
- **`zfn`** (`emit/cascade/`): emits the bare `pub struct Fn<...>` plus the hidden `__du_t3_compute_<Fn>` module containing `AsTerm` (`ExprKind::Zfn`), `__CanCall: Dtt::CanCompute` + `__LocalEval` + `impl __CanCall for Dtt::Evaluator` (DirectElim) + `impl HasEval for Fn` (`Expr`→`Value` bridge), `_ReturnCheck: Dtt::ReturnCheck` with `type _Ret: OfType<T>` / domain / `Type`, and nested child modules `_match_k`, `_block_k`, `_struct_k`, `holes::<name>`. Top-level `pub use __du_t3_compute_<Fn>::{AsTerm as <Fn>__Lambda, __CanCall as <Fn>__CanCall, __LocalEval as <Fn>__LocalEval};` re-exports land beside the struct.
- **Attachments** (`emit/attach.rs`): `impl[<...>] zfn SigPath { TArg = Expr, ... } [: <Idx = Expr, ...>] [<IArgs...>] for TargetExpr [where ...];` enforces that at least one of `SigPath` or `TargetExpr`'s head is declared in the current `program!` block and emits `impl Sig::Interface<TArgs...> for Target__Lambda` whose `Apply` GAT is bounded by `Sig::intro::__Arg_k` carriers and `Dtt::Evaluator: Sig::intro::__ApplyWhere<...>`.
- **Attached `impl zenum|zstruct Dom { ... }`** (`emit/attached.rs` + `emit/macro_def.rs`): merges into the same-block `zenum`/`zstruct` of the matching kind (mismatched kind tags emit a spanned `compile_error!`, while untagged `impl` / `unsafe impl` blocks are regular Rust items rewritten by `analyze/rust_rewrite.rs`); associated `zfn`s desugar `Self` to `__Self: Dom::Value<...>`; `[pub] macro_rules!` defines `__du_t3_<Dom>_<name>_<hash>` (deterministic per-body hash) and re-exports it as `name` inside `pub mod Dom`, keeping `$crate`-relative calls collision-free across crates.

---

## 8. Kind-Tagged `use` & `extern` Inside `program!`

```rust,ignore
du_t3::program! {
    use du_t3::std::TNat::{self is zenum, Zero is ctor, Succ is ctor, Add is zfn, Mul is zfn as NatMul};
    use TNat::{Add, Mul} is zfn;
    pub use MyDom::Ctor is ctor;
    extern TNat::{Add, Mul} is zfn;
    extern { TFn, TFn2 } is decl zfn;
    extern MyRecord is zstruct;
    ...
}
```

`emit::expand` handles `UseItem` and `ExternItem` (`syntax/use_item.rs::{UseItem, ExternItem, UseLeaf, UseKind}`):

- **`[pub] use <tree>;`** always emits Rust `use` statements, requires a qualified path, forbids `as _`, and supports per-leaf `is <kind>`, group-trailing `{...} is <kind>`, `self is <kind>` inside braces, and `as Alias` (before or after `is <kind>`):
  - **`is zfn`** re-exports `{Name, Name__CanCall, Name__LocalEval, Name__Lambda}` (aliased together under `as Alias`);
  - **`is ctor`** re-exports `{Name, Name__CanCall, Name__Lambda}`;
  - **`is zenum` / `is zstruct` / `is decl zfn`** re-export the module itself;
- **`extern <tree>;`** emits **no** Rust `use` statements and registers already-in-scope `zfn`, `zstruct`, and `decl zfn` paths in the same-block `DomainIndexTable` (`build_domain_index_table`), rejecting `zenum`/`ctor`, `pub extern`, and `as ...` (same-block `zfn`s, `decl zfn`s, and `zstruct` projections are resolved automatically from that table).

**Why required**: `rustc` never normalizes `ParamEnv` entries while normalizing goals. Constructors satisfy `HasEval<__NF = Self>` directly; wrapping an external constructor in `<Self as Ctor__CanCall>::__Dtt_Out` creates an unnormalized projection that fails `ParamEnv` matching (`E0271`/`E0277`).

---

## 9. Compute Blocks & Named Typed Holes

- **Compute blocks** (`lower/carrier.rs`): `{ let ...; ... }` lowers into `_block_k` with **topological-frontier `_Let_0.._Let_d: Dtt::ComputeBlockLayer`** layer traits (rigid `let`s grouped by DAG critical-path depth; see [foundations.md](foundations.md) §8), `Block__CanCall` carrying non-rigid `let` associated types + `type __Dtt_Block_Out`, and `Block__LocalEval`. Index bounds referencing earlier `let`s are substituted transparently (`subst_let_bound` + `ret_canon_bound_for_cancall`).
- **Inline struct literals** (`analyze/inline_lit.rs` + `lower/carrier.rs`): inline `Dom::Value<Args...> { ... }` expressions (even nested inside calls or constructors) hoist into `pub mod _struct_k` with `Carrier<Caps...>` (`Dtt::ExprKind::StructCarrier<Dom::AsType<Args...>>`) implementing `Dom::Interface<Args...>`, evaluating to `Dom::Data<Args..., _struct_k::Carrier<Caps...>>`.
- **Named typed holes** (`lower/holes.rs`): scans every expression position in a `zfn`; rejects anonymous `?`, Rust keywords (`?type`, `?match`, …), and per-`zfn` duplicates (`r#` normalized). Emits `<zfn>::holes::<name>::Hole<Caps...>` carrying `Dtt::ExprKind::Hole<super::super::AsTerm, Enclosing>`, where `Enclosing` is the exact innermost `IsHoleEnclosingKind` carrier (`ZfnApp`, `MatchArm`, `Matcher`, `BRecStepImpl`, `Block`, `Match`, `PiMotiveStep`, or `StructCarrier`). Computing arms include `IH_*` hypotheses in `Arm*__CanCall`, so a hole under a recursive arm sees its inductive hypotheses as real obligations.

---

## 10. Builtins (`du-t3-builtins`) — 12 Literal Macros

`crates/du-t3-builtins` (`proc-macro2` + `quote`, zero `syn`, modules `bigint`/`fixed_uint`/`parse`/`peano`/`radix`/`str_lit`) provides **twelve** literal expanders re-exported directly under `du_t3::*`:

### Peano literals (2)

1. **`builtin_nat_lit!(n, ZeroPath, SuccPath)`**: expands an unsuffixed non-negative integer `n` (`0..=256`, decimal / `0x` / `0o` / `0b` / `_`) into `n` nested `SuccPath` layers around `ZeroPath`. Automatically unwraps `Delimiter::None` opaque macro groups (`$n:literal`) and enforces `MAX_LITERAL = 256`; negative / fractional / suffixed / too-large values are spanned `compile_error!`s.
2. **`builtin_fin_lit!(i below n, FZeroPath, FSuccPath, ZeroPath, SuccPath)`**: expands `i below n` into `i` layers of `FSuccPath` around `FZeroPath<(n - i - 1)` layers of `SuccPath` around `ZeroPath>`, rejecting `i >= n` or values `> 256`.

### Fixed-width unsigned integer & UTF-8 string literals (2)

3. **`builtin_uint_lit!(bits, lit, NibbleData, False, True, Data8, Pair8, ..., DataW, PairW)`**: parses an unsuffixed non-negative integer literal (decimal, `0x`, `0o`, or `0b`, with `_` separators, up to 4096 bits) for a power-of-two bit width (`4`, `8..=4096`) into a balanced binary tree of canonical doubling-tower `Data<Pair<Hi, Lo>>` normal forms down to 4-bit nibbles.
4. **`builtin_str_lit!(str_lit, Empty, Cons, Byte, NibbleData, False, True)`**: parses a Rust string literal (normal `"..."` with escape sequences or raw `r#"..."#`, up to `MAX_STR_BYTES = 256` UTF-8 bytes) into a type-level UTF-8 byte list of nibble pairs.

### Arbitrary-precision radix literals (8)

All eight parse arbitrary-length unsuffixed integer literals in decimal, `0x`/`0X`, `0o`/`0O`, or `0b`/`0B` (with `_` separators) up to **4096 bits** using pure-Rust arbitrary-precision arithmetic (no `u128` cap), converting into the target base in **LSB-first** constructor order:

5. **`builtin_nn_bin_lit!`** / 6. **`builtin_bin_lit!`** — canonical Coq positive binary constructors (`One`, `X0<P>`, `X1<P>`); the signed variant accepts a leading `-` and normalizes `-0` to `<Zero>`.
7. **`builtin_nn_hex_lit!`** / 8. **`builtin_hex_lit!`** — base-16 (`<NzMod>::X{1..F}`, `<DigitMod>::X{0..F}`).
9. **`builtin_nn_oct_lit!`** / 10. **`builtin_oct_lit!`** — base-8 (`O{1..7}` / `O{0..7}`).
11. **`builtin_nn_dec_lit!`** / 12. **`builtin_dec_lit!`** — base-10 (`D{1..9}` / `D{0..9}`).

Invalid inputs — negative literals on `nn_*` or `builtin_uint_lit!`, unsupported bit widths or overflowing uint literals, strings exceeding 256 bytes, floats, type suffixes, and wrong argument counts — are rejected with spanned `compile_error!`s. The `du-t3` facade re-exports all twelve macros directly under `du_t3::*`.