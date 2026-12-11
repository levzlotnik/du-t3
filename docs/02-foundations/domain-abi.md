# Uniform Domain ABI, Sealing & Non-Vacuity

Every domain in `du-t3` — whether hand-written in `du-t3-core` (`Unit`, `Void`, `Dtt::ExprKind`) or emitted by `du_t3::program!` (`zenum`, `zstruct`, `decl zfn`) — follows the **exact same four-part module layout**: `{formation, intro, elim, conv}`.

---

## The Four Positions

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
        motive["<code>Motive { type At&lt;P&gt;: Type }</code>"]
        matcher["<code>Matcher { type Motive; arms... }</code>"]
        haselim["<code>HasElim { indices...; type Elim&lt;M&gt; }</code>"]
        motive --> matcher
        matcher --> haselim
    end

    subgraph conv ["conv"]
        beta["<code>impl HasElim for Ctor/Data/Lambda</code><br/><code>type Elim&lt;M&gt; = M::Arm&lt;...&gt;</code>"]
    end

    astrait["<code>AsTrait&lt;...&gt;</code><br/><code>Gate + TypeCheck&lt;AsType&gt; + HasElim + Eval</code><br/>(blanket impl)"]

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
        /// zenum:    pub struct Ctor<...>(...);  impl Sealed, Gate, Expr, Eval, InferType
        /// zstruct:  pub trait Interface<...>;   pub struct Data<..., I>(pub I, ...);
        /// decl zfn: pub trait Interface<...>;   pub struct Lambda<..., F>(...);
    }
    pub use intro::{ ... };

    pub mod elim {
        pub trait Motive<...>  { type At<P: HasElim<...>>: Type; }
        pub trait Matcher<...> { type Motive: Motive<...>; }
        pub trait HasElim<...> { type Elim<M: Matcher<...>>: TypeCheck<...>; }
    }
    pub use elim::{HasElim, Matcher, Motive};

    pub trait AsTrait<...>: formation::Gate<...> + TypeCheck<AsType<...>> + HasElim<...> + Eval {}
    impl<..., Term: ...> AsTrait<...> for Term {}

    pub mod conv {
        /// impl HasElim for each intro constructor -> M::{Ctor}<...>
    }
}
```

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

Because Rust trait bounds can easily become accidentally vacuous (e.g., an unsatisfiable supertrait that silently prevents *any* concrete term from matching, or an overly loose blanket that lets ill-typed terms pass), `du-t3-core` maintains compile-time **non-vacuity teeth**:
- Positive witnesses proving concrete terms inhabit `Unit::AsTrait`, `Void::Absurd<T, V>: TypeCheck<T>`, and `Dtt::ExprKind::*`.
- Negative `compile_fail` / UI fixtures proving wrong `IsDefEq` witnesses (`nonvacuity_wrong_assert_eq.rs`), rogue `Gate` impls (`rogue_gate_cross_crate.rs`), and private `seal` access (`seal_path_private.rs`) all fail with exact `rustc` error codes.
