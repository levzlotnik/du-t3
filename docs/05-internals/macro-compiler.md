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
| **Parser** | `parse/`<br/>&nbsp;&nbsp;`mod.rs`, `cursor.rs`, `common.rs`,<br/>&nbsp;&nbsp;`domain.rs`, `zfn.rs`, `body.rs`,<br/>&nbsp;&nbsp;`struct_lit.rs`, `impl_block.rs`,<br/>&nbsp;&nbsp;`rust_fn.rs`, `rust_item.rs`, `use_item.rs` | Hand-rolled cursor over `Vec<TokenTree>` emitting spanned `diagnostics::Error` on syntax errors, malformed `where` clauses, empty bounds |
| **AST** | `syntax/`<br/>&nbsp;&nbsp;`mod.rs`, `domain.rs`, `zfn.rs`,<br/>&nbsp;&nbsp;`attached.rs`, `attach.rs`,<br/>&nbsp;&nbsp;`params.rs`, `use_item.rs` | Pure syntax trees for `Zenum`, `Zstruct`, `DeclZfn` (with `{ TArgs }` / `: <Indices>` / `-> Ret`), `Zfn`, `ImplBlock`, `Attach`, `Body`, `MatchArm`, `StructLit`, `Param`, `LifetimeParam`, and kind-tagged `UseItem`/`ExternItem`/`UseLeaf`/`UseKind` |
| **Analysis** | `analyze/`<br/>&nbsp;&nbsp;`mod.rs`, `bounds.rs`, `cancall.rs`,<br/>&nbsp;&nbsp;`capture.rs`, `ctor.rs`, `inline_lit.rs`,<br/>&nbsp;&nbsp;`receiver.rs`, `recursion.rs`, `rewrite.rs`,<br/>&nbsp;&nbsp;`rust_rewrite.rs`, `scrut.rs`, `telescope.rs` | The 4-mode bound translator + 3-rule convention (`bounds`), canonical `__CanCall`/`__LocalEval` expression lowering for the `Dtt::Evaluator` ABI (`cancall`: `needs_eval_bridge`, `bridge_param_arg`, `lower_cancall_expr`), transitive capture closure (`capture`), `zenum` constructor view extraction (`ctor`), inline struct-literal recognition (`inline_lit`), `Self` receiver desugaring (`receiver`), `RecStrategy` classification + recursor-first rewriting (`recursion`), `let`/`Self`/index substitution (`rewrite`), regular Rust `fn`/`impl` rewriting (`rust_rewrite`), scrutinee resolution + arm-field bound mapping (`scrut`), telescope splitting (`telescope`) |
| **Lowering** | `lower/`<br/>&nbsp;&nbsp;`mod.rs`, `body.rs`, `carrier.rs`,<br/>&nbsp;&nbsp;`holes.rs`, `match_.rs`, `match_arm.rs`,<br/>&nbsp;&nbsp;`match_atb.rs`, `pi_motive.rs`, `ret.rs` | Builds the same-block `DomainIndexTable` (`build_domain_index_table`) and lowers standalone/associated `zfn`s into `ir::CascadeSpec`: body lowering with recursor-first rewriting (`body`), `_block_k` topological-frontier `let` layering + `_struct_k` carriers (`carrier`), named `?name` holes (`holes`), `_match_k` capture modules (`match_`), per-arm lowering (`match_arm`), scrutinee ATB checks + same-block index unification (`match_atb`), `_pi_motive` synthesis (`pi_motive`), return specs / `__LocalEval` index predicates / canonical return bounds (`ret`) |
| **IR** | `ir/`<br/>&nbsp;&nbsp;`mod.rs`, `carrier.rs`, `cascade.rs`,<br/>&nbsp;&nbsp;`common.rs`, `match_.rs`, `pi_motive.rs` | Normalized intermediate specs decoupled from raw surface parsing: `BlockSpec`/`CarrierSpec`/`LetBinding` (with `layer: Option<usize>`), `CascadeSpec`/`CascadeBody`/`ChildMod`/`HoleSpec`/`RetSpec`/`RetKind`, `DomainIndexTable`/`Telescope`/`ScopeNesting`, `MatchCaptureSpec`/`ArmSpec`/`ArmBody`/`MatchKind`/`MatchAsTypeNf`/`ScrutAtbCheck`, `PiMotiveSpec`/`PiArmSpec` |
| **Emission — domains** | `emit/domain/`<br/>&nbsp;&nbsp;`mod.rs`, `formation.rs`, `pi.rs`<br/>`emit/domain/zenum/`<br/>&nbsp;&nbsp;`mod.rs`, `ctor.rs`, `elim.rs`, `below.rs`<br/>`emit/domain/zstruct/`<br/>&nbsp;&nbsp;`mod.rs`, `items.rs`, `data.rs`, `elim.rs`, `dyn_trait.rs` | `zenum`/`zstruct`/`decl zfn` ABIs (detailed in §7) |
| **Emission — cascades** | `emit/cascade/`<br/>&nbsp;&nbsp;`mod.rs`, `carrier.rs`, `match_.rs`,<br/>&nbsp;&nbsp;`match_carrier.rs`, `match_large.rs`,<br/>&nbsp;&nbsp;`pi_motive.rs`, `traits.rs` | Bare `pub struct Fn<...>` + hidden `__du_t3_compute_<Fn>` (`mod`), `_block_k`/`_struct_k` (`carrier`), `_match_k` across all four `MatchKind`s (`match_`), `Arm*__CanCall` + nested `Match` carriers (`match_carrier`), large-elimination/`MatchAsType`/scrutinee-ATB helpers (`match_large`), `_pi_motive` + `OuterMatcher` (`pi_motive`), scope forwarding + ABI ident minting (`traits`) |
| **Emission — top level** | `emit/`<br/>&nbsp;&nbsp;`mod.rs`, `attach.rs`, `attached.rs`,<br/>&nbsp;&nbsp;`macro_def.rs`, `oblig.rs`, `render.rs` | Item dispatch + kind-tagged `use` / `extern` handling (`mod`), `impl zfn ... for Target;` with locality check (`attach`), `impl zenum\|zstruct Dom { ... }` attached items (`attached`), regular Rust `fn`/`impl` rewriting (`analyze/rust_rewrite.rs`), `[pub] macro_rules!` hidden-name lowering (`macro_def`), explicit `where` predicate validation/translation (`oblig`), shared token renderers + `module_allow` (`render`) |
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
- **`RawValue`**: `Dom::Value` → `Dom::Expr` (normalizable expression positions such as `zfn` `HasEval` impls); indexed `Expr` positions use directional index normalization (`__NF: Dom::Value<P, I: IsDefEq<E>>`) so no type carries two `HasEval::__NF` bounds (`E0284`).

`analyze/cancall.rs` then bridges each `Expr`-colored parameter to its `Value` argument (`Eval<name>` when the bound implies `HasEval`, bare `name` when already `Value`), and `lower_cancall_expr` rewrites call expressions into `Dtt::Evaluator: Fn__CanCall<...>` obligations (see [foundations.md](foundations.md)).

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

Impossible arms (`=> !`) emit `Arm*` + `Expr` + `InferType` + `Input` with **no `Normalizes`, no `HasEval`, and no `ArmCheck`** — keeping the domain `Matcher` exhaustive while never evaluating the branch. Nested `match` expressions emit `_match_k::{Match, Match__CanCall, Match__LocalEval}` carriers tagged `Dtt::ExprKind::Match<__fn::AsTerm>`.

<div class="dtt-flow" data-preset="lowering" data-legend="1:Impossible arm (=> !)|2:Real arm (VCons)|3:Exhaustive Matcher|4:Driver IR">

```rust,pane-surface
du_t3::program! {
    zfn Head<T: Type, K: TNat::Value,
             V: LenVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        match V as LenVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            /*[1*/LenVec::VNil<T> => !,/*]*/
            /*[2*/LenVec::VCons<T, M: TNat::Value, H: OfType<T>,
                          Tail: LenVec::Value<T, N = M>> => H,/*]*/
        }
    }
}
```

```rust,pane-lowered
pub mod _match_0 {
    /*[1*/pub struct ArmVNil<T, K>(...);
    impl<T: Type, K: TNat::Value> InferType for ArmVNil<T, K> {
        type Type = MatchAsType<<LenVec::VNil<T> as LenVec::Intro<T>>::N>;
    }
    impl<T: Type, K: TNat::Value> Input for ArmVNil<T, K> { ... }
    // No `ArmVNil__CanCall`, no `HasEval`, no `ArmCheck`!/*]*/

    /*[2*/pub struct ArmVCons<T, M, H, Tail, IH_Tail>(...);
    pub trait ArmVCons__CanCall<T: Type, M: TNat::Value, H: ..., Tail: ...>
        : Dtt::CanCompute { type __Dtt_Arm_Out: OfType<T> + ...; }
    impl<...> ArmVCons__CanCall<...> for Dtt::Evaluator { type __Dtt_Arm_Out = H; }
    impl<...> HasEval for ArmVCons<...> where Dtt::Evaluator: ArmVCons__CanCall<...> { ... }
    impl<...> ArmCheck for ArmVCons<...> where Dtt::Evaluator: ArmVCons__CanCall<...> {
        type Result = H;
    }/*]*/

    /*[3*/impl<T: Type, K: TNat::Value> LenVec::Matcher<T> for Matcher<T, K> {
        type Motive<N: TNat::Expr> = Motive<T, N>;
        type VNil = ArmVNil<T, K>;
        type VCons<M, H, Tail, IH_Tail> = ArmVCons<T, M, H, Tail, IH_Tail>;
    }/*]*/
}
```

```text,pane-ir
/*[4*/MatchId(_match_0)  [scrut = V : LenVec<T, Succ<K>>]
  ├─ /*[1*/Arm(VNil)   [impossible => !, no HasEval / ArmCheck]/*]*/
  └─ /*[2*/Arm(VCons)  [ArmVCons__CanCall, HasEval, ArmCheck]
       body: H/*]*/
  matcher: /*[3*/LenVec::Matcher (exhaustive) /*]*//*]*/
```

</div>

---

## 7. Emitted Rust ABI (`emit/`)

### 7.1 `zenum`

`emit/domain/zenum/` emits `formation` (seal, blanket `Gate`, `AsType`), `intro::{Intro, Ctors}`, `elim::{small, large}`, `conv`, and blanket `Term`/`Expr`/`Value` judgements. Stateful constructors emit named-field structs with `pub fn new(...) -> Self`; recursive domains add `pub mod below`.

<div class="dtt-flow" data-preset="lowering" data-titles="du_t3::program!|Emitted Rust" data-legend="1:Formation & seal|2:Constructors & __Lambda|3:Eliminators & below">

```rust,pane-surface
du_t3::program! {
    /*[1*/zenum TNat {
        /*[2*/Zero,
        Succ<Pred: TNat::Value>,/*]*/
    }/*]*/
}
```

```rust,pane-lowered
pub mod TNat {
    /*[1*/pub mod formation {
        pub struct AsType;
        pub trait Gate: seal::Sealed {}
    }
    pub trait Term:  Dtt::Term  + Intro + InferType<...> {}
    pub trait Expr:  Dtt::Expr  + Term  + HasEval<__NF: Value> {}
    pub trait Value: Dtt::Value + Elim  + HasEval<__NF = Self> + Gate {}/*]*/

    /*[2*/pub struct Zero;              // Zero__CanCall, Zero__Lambda, seal::Sealed
    pub struct Succ<Pred>(...);      // unbounded; HasEval normalizes Pred
    pub mod intro { pub trait Intro: Dtt::Intro { ... } }/*]*/

    /*[3*/pub mod elim {
        pub mod small { pub trait Motive { ... } pub trait Matcher { ... } pub trait Elim { ... } }
        pub mod large { pub trait Motive { ... } pub trait Matcher { ... } pub trait Elim { ... } }
    }
    pub mod below { pub struct BRecMatcher<...>(...); pub trait BRecStep { ... } }/*]*/
}
```

</div>

### 7.2 `zstruct`

`emit/domain/zstruct/` emits a weakened `intro::Interface: Dtt::Interface` (so inline literals need zero `where` clauses), an unbounded `Data<..., I>` carrier with `new`/`into_inner`/`Deref`/`DerefMut`, `elim::{small, large}`, and an object-safe `AsDynTrait`. DTT `::Value` fields get nominal projection structs; generic or non-`Value` fields become type aliases.

<div class="dtt-flow" data-preset="lowering" data-titles="du_t3::program!|Emitted Rust" data-legend="1:Weakened Interface|2:Data carrier & Value gate|3:AsDynTrait">

```rust,pane-surface
du_t3::program! {
    /*[1*/zstruct Monoid<A: Type> {
        type Empty: OfType<A>;
        fn combine(x: A, y: A) -> A;
    }/*]*/
}
```

```rust,pane-lowered
pub mod Monoid {
    /*[1*/pub mod intro {
        pub trait Interface<A: Type>: Dtt::Interface {
            type Empty: InferType<Type: IsDefEq<A>>; // weakened for literals
            fn combine(x: A, y: A) -> A;
        }
    }/*]*/
    /*[2*/pub struct Data<A, I>(...);
    impl<A: Type, I> InferType for Data<A, I> { ... }          // unbounded I
    impl<A: Type, I: intro::Interface<A>> Elim for Data<A, I> { ... }
    impl<A: Type, I: intro::Interface<A, Empty: OfType<A>>>
        HasEval for Data<A, I> { ... }                        // ATB-strengthened/*]*/
    /*[3*/pub trait AsDynTrait<A: Type> { fn combine(&self, x: A, y: A) -> A; }
    impl<A: Type, D: Value<A>> AsDynTrait<A> for D { ... }/*]*/
}
```

</div>

### 7.3 `decl zfn`

`emit/domain/pi.rs` lowers a Pi signature into `formation::{AsType, Gate}`, `intro::{__Arg_k, __ApplyWhere, Interface, Intro, Lambda}`, `Value::__PiInterface`, and `App`/`App__CanCall`/`App__LocalEval`. Callers invoke `App<F, Args...>` through `Dtt::Evaluator: App__CanCall<...>`.

<div class="dtt-flow" data-preset="lowering" data-titles="du_t3::program!|Emitted Rust" data-legend="1:Pi formation|2:Interface & arg carriers|3:App dispatch">

```rust,pane-surface
du_t3::program! {
    /*[1*/decl zfn TFn { A: Type, B: Type }
        <X: OfType<A>> -> OfType<B>;/*]*/
}
```

```rust,pane-lowered
pub mod TFn {
    /*[1*/pub mod formation { pub struct AsType<A, B>(...); pub trait Gate { ... } }
    pub trait Value<A: Type, B: Type>: Dtt::Value + HasEval<__NF = Self> {
        type __PiInterface: intro::Interface<A, B>;
    }/*]*/
    /*[2*/pub mod intro {
        pub trait __Arg_0<A: Type, ...>: Dtt::PiArg { ... }
        pub trait __ApplyWhere<A: Type, B: Type, X>: Dtt::PiApplyWhere {}
        pub trait Interface<A: Type, B: Type>: Dtt::PiInterface {
            type Apply<X: OfType<A>>: OfType<B>
                where Dtt::Evaluator: __ApplyWhere<A, B, X>;
        }
    }/*]*/
    /*[3*/pub struct App<F, X>(...);
    pub trait App__CanCall<F, X>: Dtt::CanCompute { type __Dtt_Out: OfType<B>; }
    impl<F, X> HasEval for App<F, X> where Dtt::Evaluator: App__CanCall<F, X> { ... }/*]*/
}
```

</div>

### 7.4 `zfn`

`emit/cascade/` emits a bare `pub struct Fn<...>` alongside a hidden `__du_t3_compute_<Fn>` module holding `AsTerm`, `__CanCall`/`__LocalEval`, `HasEval`, `_ReturnCheck`, and child modules (`_match_k`, `_block_k`, `_struct_k`, `holes`). Top-level re-exports expose `<Fn>__Lambda`, `<Fn>__CanCall`, and `<Fn>__LocalEval` next to the struct.

<div class="dtt-flow" data-preset="lowering" data-titles="du_t3::program!|Emitted Rust" data-legend="1:Public struct & re-exports|2:Hidden compute module|3:ReturnCheck & children">

```rust,pane-surface
du_t3::program! {
    /*[1*/zfn Id<T: Type, X: OfType<T>>: OfType<T> {
        X
    }/*]*/
}
```

```rust,pane-lowered
/*[1*/pub struct Id<T, X>(...);
pub use __du_t3_compute_Id::{
    AsTerm as Id__Lambda,
    __CanCall as Id__CanCall,
    __LocalEval as Id__LocalEval,
};/*]*/
/*[2*/#[doc(hidden)]
pub mod __du_t3_compute_Id {
    pub struct AsTerm;                                         // ExprKind::Zfn
    pub trait __CanCall<T: Type, X: OfType<T>>: Dtt::CanCompute {
        type __Dtt_Out: OfType<T>;
    }
    impl<T: Type, X: OfType<T>> __CanCall<T, X> for Dtt::Evaluator { ... }
    impl<T: Type, X: OfType<T>> HasEval for Id<T, X>
        where Dtt::Evaluator: __CanCall<T, X> { ... }/*]*/
    /*[3*/pub trait _ReturnCheck<...>: Dtt::ReturnCheck { type _Ret: OfType<T>; }
    /* _match_k, _block_k, _struct_k, holes::<name> *//*]*/
}
```

</div>

### 7.5 Attachments (`impl zfn`)

`emit/attach.rs` requires at least one of the `decl zfn` signature or the target head to be declared in the current `program!` block. It emits `impl Sig::Interface<TArgs...> for Target__Lambda` whose `Apply` GAT reuses the signature's `__Arg_k` and `__ApplyWhere` carriers.

<div class="dtt-flow" data-preset="lowering" data-titles="du_t3::program!|Emitted Rust" data-legend="1:Signature & target|2:Interface impl for __Lambda|3:Apply GAT">

```rust,pane-surface
du_t3::program! {
    /*[1*/impl<A: Type> zfn TFn { A = A, B = A }
        <X> for Id<A>;/*]*/
}
```

```rust,pane-lowered
/*[2*/impl<A: Type> TFn::intro::Interface<A, A> for Id__Lambda<A> {
    /*[3*/type Apply<X: TFn::intro::__Arg_0<A, ...>> = Eval<Id<A, X>>
        where Dtt::Evaluator: TFn::intro::__ApplyWhere<A, A, X>;/*]*/
}/*]*/
```

</div>

> **Attached `impl zenum|zstruct Dom { ... }`** (`emit/attached.rs` + `emit/macro_def.rs`): merges into the same-block domain of the matching kind (mismatched tags emit a spanned `compile_error!`, untagged `impl` blocks stay regular Rust rewritten by `analyze/rust_rewrite.rs`). Associated `zfn`s desugar `Self` to `__Self: Dom::Value<...>`, and `[pub] macro_rules!` re-exports a deterministic hash-mangled `__du_t3_<Dom>_<name>_<hash>` inside `pub mod Dom`.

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