# Named `?name` Typed-Hole Engine (`holes/`)

The typed-hole engine (`crates/du-t3-driver/src/holes/`, 7 focused modules) runs during Phase 1 and stores every analyzed hole directly on `Program<'tcx>.holes: HashMap<HoleId, HoleInfo<'tcx>>` in the pure `'tcx` / `DefId` domain.

---

## Seven-Module Pipeline (`holes/`)

```mermaid
flowchart LR
    expr["<code>Dtt::ExprKind::Hole</code><br/><code>&lt;Owner::AsTerm, Enclosing&gt;</code>"]
    site["<code>site.rs</code><br/>7 structural <code>HoleSite</code> kinds"]
    ctx["<code>context.rs</code><br/>in-scope bindings &amp; bounds"]
    infer["<code>infer.rs</code><br/>backwards obligation walk"]
    lat["<code>lattice.rs</code><br/><code>rustc</code>-solver meet-semilattice"]
    sug["<code>suggest.rs</code><br/><code>in_scope</code> · GADT ctors · <code>zfns</code>"]
    view["<code>view.rs</code> + <code>pretty.rs</code><br/>serializable <code>HoleInfoView</code>"]

    expr --> site
    expr --> ctx
    site --> infer
    ctx --> infer
    infer --> lat
    lat --> sug
    ctx --> sug
    lat --> view
    sug --> view
    site --> view
    ctx --> view
```

---

## Step 1 — Exact Site Resolution (`site.rs`)

Because `du-t3-macros` tags every `<zfn>::holes::<name>::Hole<Caps...>` with `Dtt::ExprKind::Hole<Owner::AsTerm, Enclosing>`, `site.rs` inspects `Enclosing`'s `IsHoleEnclosingKind` directly — zero guesswork:

| `Enclosing` Carrier Kind | Resolved `HoleSite` |
|---|---|
| `ZfnApp<Fn>` | `zfn_body` |
| `MatchArm<Dom, M, Of>` | `match_arm` |
| `Matcher<Dom, Of>` | `match_scrutinee` |
| `Block<In>` | `let_rhs` (if inside a `let` assoc type) or `block_tail` (if inside `__Return`) |
| `StructCarrier<Of>` | `struct_field` (if inside a `type Field = ...;`) or `struct_type_arg` (if inside `Dom::Interface<Args...>`) |

---

## Step 2 — Local Context (`context.rs`)

Reads the `Enclosing` carrier's generics and `explicit_predicates_of`, collecting every ambient lifetime and type parameter (`N`, `P`, `Self`, `'a`, …) in declaration order, filtering internal ABI noise, and reducing each binding's bounds through `lattice.rs`.

---

## Step 3 — Backwards Obligation Inference (`infer.rs`)

Starting from the outer obligation on the enclosing expression (for instance `<ArmSucc as Eval>::__DttEvalOut: TNat::AsTrait` or `let X: Bound = ...`), `infer.rs` walks **inward** toward `?name`:

- **Direct target (`?name` is the entire RHS)**: records the expected bound directly on `?name`.
- **Constructor application (`TNat::Succ<?inner>`, `TVec::VCons<T, K, ?h, ?t>`)**: unifies the constructor's generic parameters via `compat::unique_impl_obligations` and extracts the parameter bounds + ATB index equalities at `?name`'s argument position.
- **Function / Pi call (`TNat::Add::Call<?lhs, B>`, `Sig::Call<..., F, ?x>`)**: pulls the callee's parameter bounds onto `?lhs` as **direct** obligations, and keeps any cross-argument obligations (such as `(): TNat::Add::CanCall<?lhs, B>` or `IsDefEq` preconditions) as **indirect** obligations.
- **Multiple occurrences / nested wrappers**: intersects all collected obligations on `?name`.

---

## Step 4 — Meet-Semilattice Reduction (`lattice.rs`)

Raw elaborated Rust bounds contain redundant supertraits (for example `TNat::AsTrait` already implies `TypeCheck<TNat::AsType>`, `InferType`, `TNat::HasElim`, `Eval`, and `Expr`). `lattice.rs` uses **`rustc`'s own trait solver** (`compat::predicate_must_hold` in an `elaborated_param_env`) to keep **only the maximal elements** of the implication order — so `?name`'s `goal.direct` cleanly reads `["TNat::AsTrait"]` instead of six redundant traits!

---

## Step 5 — Solver-Validated Suggestions (`suggest.rs`)

Given `goal.direct` and the hole's `ParamEnv`, `suggest.rs` queries `rustc`'s trait solver to populate three ranked lists:
1. **`in_scope`**: local context bindings whose bounds satisfy every direct obligation.
2. **`constructors`**:
   - For a `zenum`: every constructor whose instantiated type/index equalities unify with `goal.direct` (**GADT-filtered** — e.g. `TVec::VNil` is automatically excluded when `N = TNat::Succ<K>`!).
   - For a `zstruct`: a paste-ready inline struct-literal skeleton (`Config::AsTrait { type Tag = ...; }`).
   - For a `decl zfn` Pi goal: every compatible attached `Sig::Lambda<..., Handle::AsTerm>` discovered in `prog.attachments_by_sig`.
3. **`functions`**: callable `zfn` templates (`Callee::Call<...>`) whose return bound satisfies `goal.direct`.

---

## Step 6 — Projection to `HoleInfoView` (`view.rs`)

`holes/view.rs` projects `HoleInfo<'tcx>` through `pretty.rs` into the `rustc_private`-free `HoleInfoView` serialized directly by `cargo du-t3 holes --json`, MCP `du_t3_holes`, and LSP `hover` / `codeAction`.
