# Uniform Module Convention, Domain ABI & Sealing

The **"U"** in **`du-t3`** (**Dependent *Uniform* Type Theory in Traits**) is its **uniform module convention**: Rust's module system is not merely organizational sugar — it actively participates in sealing, lexical scoping, computation, and cross-crate reflection. Both `du-t3-macros` (via `convention.rs`) and `du-t3-driver` (via `Program::module(def_id) -> ModuleRef`) speak this exact same module ABI.

---

## The Nine Uniform Module Conventions

Every DTT domain **and** every computational step mints a Rust module with a fixed, predictable internal contract:

| Module Kind | Minted Module Path | Role in Computation / Type Theory | Key Items Inside the Module |
|---|---|---|---|
| **`zenum`** | `pub mod Dom` | Closed inductive type / GADT | `{formation, intro, elim, conv}`, `AsType`, `AsTrait`, `Ctor`s, attached `impl Dom` items |
| **`zstruct`** | `pub mod Dom` | Dependent record + runtime carrier | `{formation, intro, elim, conv}`, `Interface`, `Data<..., I>`, `AsTrait`, `AsDynTrait`, field aliases |
| **`decl zfn`** | `pub mod Sig` | First-class dependent Pi type | `{formation, intro, elim, conv}`, 0-generic `Input` & `ReturnCheck`, `Interface`, `Lambda`, `App`/`CanCall`/`Call` |
| **`zfn`** | `pub mod Fn` (or `Dom::Fn`) | Clause function & lexical root | `AsTerm`, `App`, `CanCall`, `Call`, plus child `_match_k` / `_block_k` / `_struct_k` / `holes` modules |
| **Match cascade** | `pub mod _match_k` | Lazy branch elimination & capture scope | `MatchAsType`, `Motive`, `Matcher<Caps...>`, `Arm{Ctor}<Caps..., Fields...>`, `ArmCheck`, `__scope`/`__fn` |
| **Compute block** | `pub mod _block_k` | Sequential `let` bindings & lexical scope | `LocalCapture<Caps...>`, `ComputeBlock` (`type X: Bound = ...;`, `type __Return = ...;`) |
| **Struct literal** | `pub mod _struct_k` | Anonymous inline `zstruct` witness | `Carrier<Caps...>` implementing `Dom::Interface<Args...>` |
| **Named typed hole** | `pub mod holes { pub mod <name> }` | Uninhabited hole carrier scoped to its owner `zfn` | `Hole<Caps...>` tagged with `Dtt::ExprKind::Hole<Owner::AsTerm, Enclosing>` |
| **Pi attachment** | `pub mod adapters { pub mod pi_<hash> }` | Collision-free cross-crate `impl Fn as Sig;` bridge | `Adapter<...>` implementing `Sig::Input`, `Eval`, `Sig::ReturnCheck` + `impl Sig::Interface for Handle::AsTerm` |

```mermaid
flowchart TD
    dom["Domain Module: <code>pub mod Dom</code><br/>(<code>zenum</code> / <code>zstruct</code> / <code>decl zfn</code>)<br/><code>{formation, intro, elim, conv}</code> + <code>AsTrait</code>"]
    zfn["Function Module: <code>pub mod MyFn</code><br/><code>AsTerm</code> · <code>App</code> · <code>CanCall</code> · <code>Call</code>"]
    m0["<code>pub mod _match_0</code><br/><code>Motive</code> · <code>Matcher</code> · <code>Arm*</code>"]
    b0["<code>pub mod _block_0</code><br/><code>LocalCapture</code> · <code>ComputeBlock</code>"]
    s0["<code>pub mod _struct_0</code><br/><code>Carrier</code> (<code>impl Interface</code>)"]
    h["<code>pub mod holes::&lt;name&gt;</code><br/><code>Hole&lt;Caps...&gt;</code>"]
    ad["<code>pub mod adapters::pi_&lt;hash&gt;</code><br/><code>Adapter&lt;...&gt;</code> (<code>impl Input + Eval + ReturnCheck</code>)"]

    dom -. "attached via <code>impl Dom</code>" .-> zfn
    dom -. "attached via <code>impl ... as Sig;</code>" .-> ad
    zfn --> m0
    zfn --> b0
    zfn --> s0
    zfn --> h
    m0 -. "nested match" .-> b0
```

Because each nested expression mints its own module, Rust's visibility rules (`pub(super) mod seal`), path scoping (`__scope`, `__fn`), and nominal struct separation (`Arm*`, `LocalCapture`, `Carrier`, `Hole`, `Adapter`) do the heavy lifting of lexical scoping and sealing natively inside `rustc`.

---

## Recursive Module Nesting Inside `zfn`

A key property of `du_t3::program!` is that **`zfn` emission does not flatten nested expressions into a single module** — it **recursively nests Rust `pub mod`s** (`emit_child_mod` inside `emit/cascade/{mod,match_,carrier}.rs`) so the emitted Rust module tree mirrors the exact syntactic nesting of the `zfn`'s own implementation 1-to-1.

Consider a `zfn` whose body nests a `match`, a `{ let ...; ... }` compute block inside one arm, an inner `match` in that block's tail, and an inline `zstruct` literal inside one of the inner arms:

```rust
zfn Process<N: TNat::AsTrait, M: Mode::AsTrait>: Config::AsTrait {
    match N {
        TNat::Zero => Config::AsTrait { type Tag = M; const MAX_RETRIES: usize = 0; },
        TNat::Succ<K: TNat::AsTrait> => {
            let Twice: TNat::AsTrait = TNat::Add::Call<K, K>;
            match M {
                Mode::Fast => Config::AsTrait { type Tag = Mode::Fast; const MAX_RETRIES: usize = 1; },
                Mode::Safe => Config::AsTrait { type Tag = Mode::Safe; const MAX_RETRIES: usize = 3; },
            }
        }
    }
}
```

`du-t3-macros` lowers that body into a **recursively nested module hierarchy** matching every lexical scope of `Process`:

```mermaid
flowchart TD
    fn["<code>pub mod Process</code><br/><code>AsTerm</code> · <code>App&lt;N, M&gt;</code> · <code>CanCall</code> · <code>Call</code>"]
    m0["<code>pub mod _match_0</code> (outer <code>match N</code>)<br/><code>Matcher</code> · <code>ArmZero</code> · <code>ArmSucc</code>"]
    s_zero["<code>pub mod _struct_0</code> (inline literal in <code>Zero</code> arm)<br/><code>Carrier</code> (<code>impl Config::Interface</code>)"]
    b0["<code>pub mod _block_0</code> (<code>{ let Twice = ...; ... }</code> in <code>Succ</code> arm)<br/><code>LocalCapture&lt;K, M&gt;</code> · <code>ComputeBlock</code>"]
    m1["<code>pub mod _match_0</code> (inner <code>match M</code> in block tail)<br/><code>Matcher</code> · <code>ArmFast</code> · <code>ArmSafe</code>"]
    s_fast["<code>pub mod _struct_0</code> (<code>Fast</code> arm literal)<br/><code>Carrier</code>"]
    s_safe["<code>pub mod _struct_1</code> (<code>Safe</code> arm literal)<br/><code>Carrier</code>"]

    fn --> m0
    m0 --> s_zero
    m0 --> b0
    b0 --> m1
    m1 --> s_fast
    m1 --> s_safe
```

In emitted Rust, each nested module owns only its local carriers and forwards its lexical context cleanly via `__scope` and `__fn`:

```rust
pub mod Process {
    use super::*;
    use super as __scope;
    use self as __fn;

    pub struct AsTerm;
    pub struct App<N: TNat::AsTrait, M: Mode::AsTrait>(...);

    /// Outer `match N`
    pub mod _match_0 {
        use super::__fn::*;
        use super::__scope;
        use super::__fn;

        pub struct MatchAsType;
        pub struct Motive;
        pub struct Matcher<M: Mode::AsTrait>(...);
        pub struct ArmZero<M: Mode::AsTrait>(...);
        pub struct ArmSucc<M: Mode::AsTrait, K: TNat::AsTrait>(...);

        /// Inline `Config::AsTrait { ... }` inside `ArmZero`
        pub mod _struct_0 {
            use super::__fn::*; use super::__scope; use super::__fn;
            pub struct Carrier<M: Mode::AsTrait>(...);
        }

        /// `{ let Twice = ...; ... }` inside `ArmSucc`
        pub mod _block_0 {
            use super::__fn::*; use super::__scope; use super::__fn;
            pub struct LocalCapture<M: Mode::AsTrait, K: TNat::AsTrait>(...);
            pub trait ComputeBlock<M: Mode::AsTrait, K: TNat::AsTrait>: Dtt::ComputeBlock + Capture<M, K> {
                type Twice: TNat::AsTrait;
                type __Return: Config::AsTrait;
            }

            /// Inner `match M` in the block's tail
            pub mod _match_0 {
                use super::__fn::*; use super::__scope; use super::__fn;
                pub struct Matcher<...>(...);
                pub struct ArmFast<...>(...);
                pub struct ArmSafe<...>(...);

                pub mod _struct_0 { pub struct Carrier<...>(...); }
                pub mod _struct_1 { pub struct Carrier<...>(...); }
            }
        }
    }
}
```

### Why This Recursive Nesting Matters

1. **Zero name collisions at any depth**: Every `_match_k`, `_block_k`, and `_struct_k` is scoped strictly to its parent lexical block. Two nested matches can both define `MatchAsType`, `Motive`, `Matcher`, and `Arm*` without global flat name mangling.
2. **Depth-invariant scope forwarding (`__scope` & `__fn`)**: Every child module starts with `use super::__fn::*; use super::__scope; use super::__fn;`. No matter how deeply nested a `match`, compute block, or struct literal sits, user `use` imports from the top of `Process`, recursive calls to `Process::Call<...>`, and owning-function tags (`Dtt::ExprKind::Block<__fn::AsTerm>`, `Hole<__fn::AsTerm, ...>`) resolve identically without ever counting `super::super::super::...`.
3. **1-to-1 reflection in `du-t3-driver`**: Because the emitted Rust module tree literally *is* the `zfn`'s lexical tree, `du-t3-driver` reconstructs parent/child relationships (`MatchOwner`, `BlockDef`, `StructLitDef`, `HoleSite`) directly from `rustc`'s module hierarchy and `Dtt::ExprKind` tags.[^hole-layout]

---

## The Four Domain Positions (`{formation, intro, elim, conv}`)

Every domain in `du-t3` — whether hand-written in `du-t3-core` (`Unit`, `Void`, `Dtt::ExprKind`) or emitted by `du_t3::program!` (`zenum`, `zstruct`, `decl zfn`) — follows the **exact same four-part module layout**: `{formation, intro, elim, conv}`.

```mermaid
flowchart TD
    subgraph formation ["formation"]
        sealed["<code>seal::Sealed</code> (<code>pub(super)</code>)"]
        gate["<code>Gate&lt;...&gt;: Sealed</code>"]
        astype["<code>AsType&lt;...&gt;: Expr + Eval + Type</code>"]
        sealed --> gate
    end

    subgraph intro ["intro"]
        ctor["<code>Ctor</code> / <code>Data&lt;..., I&gt;</code> / <code>Lambda&lt;..., F&gt;</code><br/><code>impl Sealed + Gate + Expr + Eval + InferType</code>"]
    end

    subgraph elim ["elim"]
        motive["<code>Motive: Dtt::Motive { type At&lt;P&gt;: Type }</code>"]
        matcher["<code>Matcher: Dtt::Matcher { type Motive; arms... }</code>"]
        haselim["<code>HasElim: Dtt::HasElim { indices...; type Elim&lt;M&gt; }</code>"]
        motive --> matcher
        matcher --> haselim
    end

    subgraph conv ["conv"]
        beta["<code>impl HasElim for Ctor/Data/Lambda</code><br/><code>type Elim&lt;M&gt; = M::Arm&lt;...&gt;</code>"]
    end

    astrait["<code>AsTrait&lt;...&gt;: Dtt::AsTrait</code><br/><code>Gate + TypeCheck&lt;AsType&gt; + HasElim + Eval</code><br/>(blanket impl)"]

    ctor -. "implements" .-> sealed
    ctor -. "infers" .-> astype
    ctor --> beta
    beta -. "implements" .-> haselim
    gate --> astrait
    astype --> astrait
    haselim --> astrait
```

```rust
pub mod Dom {
    pub mod formation {
        pub(super) mod seal { pub trait Sealed {} }
        pub trait Gate<...>: seal::Sealed {}
        pub struct AsType<...>(...);          /// impl Expr, Eval, Type
    }
    pub use formation::AsType;

    pub mod intro {
        /// zenum:    pub struct Ctor<...>(...);              impl Sealed, Gate, Expr, Eval, InferType
        /// zstruct:  pub trait Interface<...>: Dtt::Interface; pub struct Data<..., I>(pub I, ...);
        /// decl zfn: pub trait Interface<...>: Dtt::Interface; pub struct Lambda<..., F>(...);
    }
    pub use intro::{ ... };

    pub mod elim {
        pub trait Motive<...>: Dtt::Motive  { type At<P: HasElim<...>>: Type; }
        pub trait Matcher<...>: Dtt::Matcher { type Motive: Motive<...>; }
        pub trait HasElim<...>: Dtt::HasElim + Sized { type Elim<M: Matcher<...>>: TypeCheck<...>; }
    }
    pub use elim::{HasElim, Matcher, Motive};

    pub trait AsTrait<...>: Dtt::AsTrait + formation::Gate<...> + TypeCheck<AsType<...>> + HasElim<...> + Eval {}
    impl<..., Term: ...> AsTrait<...> for Term {}

    pub mod conv {
        /// impl HasElim for each intro constructor -> M::{Ctor}<...>
    }
}
```

Every domain **must** define all four domain traits (`AsTrait`, `elim::Motive`, `elim::Matcher`, and `elim::HasElim` with its `Elim<M>` GAT) as subtraits of the global `Dtt::*` markers — omitting an eliminator is rejected as a hard `[dtt]` `MalformedDomain` error by `du-t3-driver`.

---

## Why Sealing Works Cross-Crate

`formation::seal` is `pub(super)` — visible inside `pub mod Dom`, completely private everywhere outside it:
1. Only `Dom::intro` can write `impl seal::Sealed for ...`.
2. `formation::Gate` is public to **name** in bounds, but sealed to **implement** because `Gate: seal::Sealed`.
3. Downstream crates attempting `impl Dom::formation::Gate for Rogue {}` fail with **`E0277`** (`Rogue: seal::Sealed` is not satisfied).
4. Downstream crates attempting `impl Dom::formation::seal::Sealed for Rogue {}` fail with **`E0603`** (`module seal is private`).

This guarantees that in any crate, every concrete inhabitant of `Dom::AsTrait<...>` is strictly one of `Dom`'s declared constructors (`zenum`), `Dom::Data<..., I>` (`zstruct`), or `Dom::Lambda<..., F>` (`decl zfn`).

---

## Kernel Domains: `Unit` and `Void`

The kernel provides two canonical zero-dependency domains obeying this exact ABI:

- **`Unit`** (`crates/du-t3-core/src/unit.rs`): the full expanded `zenum Unit { Tt }` ABI. Used as a trivial witness domain and in probe evaluations (`__Eval<__U: Unit::AsTrait>`).
- **`Void`** (`crates/du-t3-core/src/void.rs`): the full expanded `zenum Void {}` ABI (empty `intro` and `conv`, zero-arm `Matcher`, uninhabited sealed `AsTrait`), plus **ex falso quodlibet**:
  ```rust
  pub type Absurd<T: Type, V: AsTrait> = <V as elim::HasElim>::Elim<AbsurdMatcher<T>>;
  ```
  For any abstract `V: Void::AsTrait` and any `T: Type`, `Void::Absurd<T, V>` satisfies `TypeCheck<T>` with zero `unsafe` and zero constructors for `Void`.

---

## Non-Vacuity & Regression Teeth (`crates/du-t3-core/src/teeth.rs`)

Because Rust trait bounds can easily become accidentally vacuous (e.g., an unsatisfiable supertrait that silently prevents *any* concrete term from matching, or an overly loose blanket that lets ill-typed terms pass), `du-t3-core` maintains unit-test-gated (`#[cfg(test)] mod teeth;`) compile-time **non-vacuity teeth**:
- Positive witnesses proving concrete terms inhabit `Unit::AsTrait`, `Void::Absurd<T, V>: TypeCheck<T>`, and `Dtt::ExprKind::*`.
- Negative `compile_fail` / UI fixtures proving wrong `IsDefEq` witnesses (`nonvacuity_wrong_assert_eq.rs`), rogue `Gate` impls (`rogue_gate_cross_crate.rs`), and private `seal` access (`seal_path_private.rs`) all fail with exact `rustc` error codes.

[^hole-layout]: Named typed holes are kept flat per function under `Process::holes::<name>` so `?name` paths are unique within `Process`, while their `Dtt::ExprKind::Hole<__fn::AsTerm, Enclosing>` tag points directly to the exact nested `MatchArm`, `Matcher`, `Block`, `StructCarrier`, or `ZfnApp` carrier that encloses them.
