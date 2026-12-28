# Type Theory Rosetta Stone & Error Maps

If you come from **Lean 4**, **Agda**, **Coq / Rocq**, or **Idris 2**, this chapter translates dependent-type-theory constructs straight into `du-t3`'s surface syntax and Rust trait ABI — and maps every DTT failure mode to both its exact **stable `rustc` error code** (verified across **76 live UI fixtures** in `crates/du-t3-corpus/tests/ui/`, driven by `crates/du-t3-corpus/tests/fail.rs`) and its **`[dtt]` `cargo-du-t3` diagnostic**.

---

## 1. Core Mental Model for Type Theorists

- **Universe (`Type`)**: Open Rust trait `du_t3::Type: HasEval`. Reflected type formers (`TNat::AsType`, `TVec::AsType<T>`) are zero-sized `struct`s implementing `Type`. Large elimination lifts into `elim::large::LargerType` (`SortBump`) with Tarski codes (`SortWrap<OutTy>` decoding via `LargeInfer::__DttUnwrap: Type`).
- **Typing judgement (`Γ ⊢ e : T`)**: the polymorphic value judgement **`e: OfType<T>`** (= blanket `Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>`, enforcing subject reduction). Domain membership is expressed by the blanket NbE judgements `Dom::Term` (lazy syntax), `Dom::Expr` (normalizable expressions), and sealed `Dom::Value` (evaluated mono-safe normal forms inside constructors, matchers, `__CanCall` parameters, and runtime structs).
- **Single-trait userspace (`Dom::Value`)**: inside `du_t3::program!`, users write only `Dom::Value` (plus `:=` and `Eval<L> = R`); the macro lowers across `Dom::Term`, `Dom::Expr`, and `Dom::Value`. Definitional equality is decided by normalizing both sides under `HasEval::__NF` — normalization-by-evaluation performed *inside* rustc's solver via the sealed `Dtt::Evaluator`.
- **Definitional equality (`e₁ ≡ e₂`)**: `e₁ := e₂` (desugaring to `e₁: IsDefEq<e₂>`, i.e. `HasEval<__NF = Eval<Rhs>>`), decided by `rustc`'s trait solver on both the default and next solvers.
- **No `Prop` / theorem-proving library**: Formal theorem proving (`Eq`, `Not`, `Decidable`) is an intentional non-goal (parked in [`IDEAS.md`](https://github.com/levzlotnik/du-t3/blob/main/IDEAS.md)). Impossible GADT branches use `=> !`.

---

## 2. Side-by-Side: Lean 4, `du-t3`, and Emitted Rust

### 2.1 Indexed Family & Total `head` (`LenVec` / `Head`)

Compare Lean 4's indexed `Vec` and total `head` against `du-t3` and the trimmed Rust output from `cargo rustc -- -Zunpretty=expanded`:

<div class="dtt-flow" data-preset="rosetta" data-legend="1:Indexed family|2:VNil / nil|3:VCons / cons|4:Total head">

```text,pane-lean
/*[1*/inductive Vec (α : Type) : Nat → Type where/*]*/
  /*[2*/| nil  : Vec α 0/*]*/
  /*[3*/| cons : α → Vec α n → Vec α (n + 1)/*]*/

/*[4*/def Vec.head : Vec α (n + 1) → α
  | .cons a _ => a/*]*/

#eval (Vec.cons 7 (Vec.cons 3 Vec.nil)).head  -- 7
```

```rust,pane-surface
du_t3::program! {
    /*[1*/zenum LenVec<T: Type>: <N: TNat::Value> -> Type/*]*/ {
        /*[2*/VNil<T> => LenVec::Value<T, N = TNat::Zero>,/*]*/
        /*[3*/VCons<T, K: TNat::Value, Head: OfType<T>,
              Tail: LenVec::Value<T, N = K>>
            => LenVec::Value<T, N = TNat::Succ<K>>,/*]*/
    }

    /*[4*/zfn Head<T: Type, K: TNat::Value,
             V: LenVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        match V as LenVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            LenVec::VNil<T> => !,
            LenVec::VCons<T, M: TNat::Value, H: OfType<T>,
                          Tail: LenVec::Value<T, N = M>> => H,
        }
    }/*]*/
}
```

```rust,pane-lowered
pub mod LenVec {
    pub mod intro {
        /*[1*/pub trait Intro<T: Type>: Dtt::Intro
            + InferType<Type = AsType<T, Self::N>>
        {
            type N: TNat::Expr;
        }/*]*/
        /*[2*/pub struct VNil<T>(...);
        impl<T: Type> Intro<T> for VNil<T> {
            type N = TNat::Zero;
        }/*]*/
        /*[3*/pub struct VCons<T, K, Head, Tail>(...);
        impl<T: Type, K: TNat::Expr, ...> Intro<T>
            for VCons<T, K, Head, Tail>
        {
            type N = TNat::Succ<K>;
        }/*]*/
    }
}
/*[4*/pub mod __du_t3_compute_Head {
    pub mod _match_0 {
        pub struct ArmVNil<T, K>(...); // no ArmCheck / HasEval
        pub struct ArmVCons<T, M, H, Tail, IH_Tail>(...);
    }
}/*]*/
```

</div>

### 2.2 Inductive Type & Structural Recursion (`Nat` / `Add`)

<div class="dtt-flow" data-preset="rosetta" data-legend="1:Inductive Nat|2:Base case (Zero)|3:Recursive step (Succ)">

```text,pane-lean
/*[1*/inductive Nat where
  | zero : Nat
  | succ : Nat → Nat/*]*/

def Nat.add : Nat → Nat → Nat
  /*[2*/| .zero,   m => m/*]*/
  /*[3*/| .succ p, m => .succ (Nat.add p m)/*]*/
```

```rust,pane-surface
du_t3::program! {
    /*[1*/zenum TNat {
        Zero,
        Succ<N: TNat::Value>,
    }/*]*/

    zfn Add<A: TNat::Value, M: TNat::Value>: TNat::Value {
        match A {
            /*[2*/TNat::Zero => M,/*]*/
            /*[3*/TNat::Succ<P: TNat::Value> =>
                TNat::Succ<Add<P, M>>,/*]*/
        }
    }
}
```

```rust,pane-lowered
/*[1*/pub mod TNat {
    pub mod intro {
        pub struct Zero;
        pub struct Succ<N>(...);
    }
    pub mod elim { /* small::Elim, large::Elim */ }
}/*]*/
pub mod __du_t3_compute_Add {
    pub mod _match_0 {
        /*[2*/pub struct ArmZero<M>(...); // __Dtt_Arm_Out = M/*]*/
        /*[3*/pub struct ArmSucc<M, P, IH_P>(...);
        // ArmSucc__CanCall: Dtt::CanCompute + Add__CanCall<P, M>/*]*/
    }
}
```

</div>

### 2.3 Error Modes & Verification Matrix (Lean 4 vs `du-t3`)

Each 2×2 matrix below compares **Lean 4.29.1** and **`du-t3`** (`rustc 1.99.1`) on the same program. Use the **`cargo du-t3 | cargo check`** toggle in the bottom-right cell to compare `cargo-du-t3`'s `[dtt]` diagnostics against raw `rustc` output.

#### Non-exhaustive pattern match (`pred` / `Pred`)

<div class="dtt-flow" data-preset="matrix"
  data-col-labels="Lean 4|du-t3"
  data-row-labels="Source|Output"
  data-titles="Lean 4|du-t3|Lean 4 output|cargo du-t3 / cargo check"
  data-legend="1:Incomplete match|2:Missing Zero case">

```text,pane-lean
/*[1*/def pred : Nat → Nat
  | .succ n => n/*]*/
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /*[1*/zfn Pred<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Succ<K: TNat::Value> => K,
        }
    }/*]*/
}
```

```text,pane-term
$ lean missing_arm.lean
missing_arm.lean:2:2: error: Missing cases:
/*[2*/Nat.zero/*]*/
```

```text,pane-dtt
$ cargo du-t3 check
error: [dtt] non-exhaustive match on `du_t3::std::TNat` in `Pred`: /*[2*/missing `Zero`/*]*/
 --> missing_arm/src/lib.rs:5:9
  |
5 |     zfn Pred<N: TNat::Value>: TNat::Value {
  |         ^^^^
  |
  = help: add the missing arm(s):
              du_t3::std::TNat::Zero => ...
```

```text,pane-rustc,alt
$ cargo check
error[E0046]: not all trait items implemented, /*[2*/missing: `Zero`/*]*/
 --> missing_arm/src/lib.rs:6:9
  |
6 |         match N {
  |         ^^^^^ missing `Zero` in implementation
  |
  = help: implement the missing item: `type Zero = /* Type */;`
```

</div>

#### Definitional equality mismatch (`2 + 3 = 4`)

<div class="dtt-flow" data-preset="matrix"
  data-col-labels="Lean 4|du-t3"
  data-row-labels="Source|Output"
  data-titles="Lean 4|du-t3|Lean 4 output|cargo du-t3 / cargo check"
  data-legend="1:False equality assertion|2:Normalized mismatch (5 vs 4)">

```text,pane-lean
/*[1*/example : 2 + 3 = 4 := rfl/*]*/
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

pub fn check() {
    /*[1*/assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>();/*]*/
}
```

```text,pane-term
$ lean def_eq.lean
def_eq.lean:1:23: error: Type mismatch
  rfl
has type
  ?m.16 = ?m.16
but is expected to have type
  /*[2*/2 + 3 = 4/*]*/
```

```text,pane-dtt
$ cargo du-t3 check
error: [dtt] definitional equality failed: /*[2*/expected `du_t3::std::TNat::lit!(4)`, found `du_t3::std::TNat::lit!(5)`/*]*/
 --> def_eq/src/lib.rs:7:5
  |
7 |     assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>();
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = note: the normalized LHS and RHS are not equal
```

```text,pane-rustc,alt
$ cargo check
error[E0271]: type mismatch resolving `<Succ<_> as HasEval>::__NF == Succ<_>`
 --> def_eq/src/lib.rs:7:20
  |
7 | ...sert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>();
  |                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ /*[2*/expected `Succ<Succ<Succ<Succ<Succ<Zero>>>>>`, found `Succ<Succ<Succ<Succ<Zero>>>>`/*]*/
  |
  = note: expected struct `Succ<Succ<Succ<Succ<Succ<Zero>>>>>`
             found struct `Succ<Succ<Succ<Succ<Zero>>>>`
  = note: required for `Add<Succ<Succ<Zero>>, Succ<_>>` to implement `IsDefEq<Succ<Succ<Succ<Succ<Zero>>>>>`
note: required by a bound in `assert_defeq`
 --> def_eq/src/lib.rs:4:20
  |
4 | fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
  |                    ^^^^^^^^^^ required by this bound in `assert_defeq`
```

</div>

#### Calling non-empty `head` on `nil` / `VNil`

<div class="dtt-flow" data-preset="matrix"
  data-col-labels="Lean 4|du-t3"
  data-row-labels="Source|Output"
  data-titles="Lean 4|du-t3|Lean 4 output|cargo du-t3 / cargo check"
  data-legend="1:Empty vector passed to head|2:Index mismatch (0 vs succ)">

```text,pane-lean
inductive Vec (α : Type) : Nat → Type where
  | nil  : Vec α 0
  | cons : α → Vec α n → Vec α (n + 1)

def Vec.head : Vec α (n + 1) → α
  | .cons a _ => a

/*[1*/#check Vec.head (Vec.nil : Vec Nat 0)/*]*/
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum LenVec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => LenVec::Value<T, N = TNat::Zero>,
        VCons<T, K: TNat::Value, Head: OfType<T>,
              Tail: LenVec::Value<T, N = K>>
            => LenVec::Value<T, N = TNat::Succ<K>>,
    }

    zfn Head<T: Type, K: TNat::Value,
             V: LenVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        match V as LenVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            LenVec::VNil<T> => !,
            LenVec::VCons<T, M: TNat::Value, H: OfType<T>,
                          Tail: LenVec::Value<T, N = M>> => H,
        }
    }
}

pub fn trigger() {
    fn force<X: HasEval>() {}
    /*[1*/force::<Head<TNat::AsType, TNat::Zero, LenVec::VNil<TNat::AsType>>>();/*]*/
}
```

```text,pane-term
$ lean vec_head_nil.lean
vec_head_nil.lean:8:16: error: Application type mismatch: The argument
  Vec.nil
has type
  /*[2*/Vec Nat 0/*]*/
but is expected to have type
  /*[2*/Vec ?m.1 (?m.2 + 1)/*]*/
in the application
  Vec.nil.head
```

```text,pane-dtt
$ cargo du-t3 check
error[E0271]: type mismatch resolving `<Succ<Zero> as HasEval>::__NF == Zero`
  --> vec_head_nil/src/lib.rs:24:13
   |
24 |     force::<Head<TNat::AsType, TNat::Zero, LenVec::VNil<TNat::AsType>>>();
   |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ /*[2*/expected `Zero`, found `Succ<Zero>`/*]*/
   |
   = note: required for `du_t3::std::TNat::Zero` to implement `IsDefEq<Succ<Zero>>`
   = note: [dtt] definitional equality failed: the normalized LHS and RHS are not equal

error[E0277]: `ArmVNil<AsType, Zero>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
  --> vec_head_nil/src/lib.rs:24:13
   |
24 |     force::<Head<TNat::AsType, TNat::Zero, LenVec::VNil<TNat::AsType>>>();
   |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `ArmVNil<AsType, Zero>` is not evaluable (`HasEval`)
   |
   = note: [dtt] DTT call/signature mismatch: check argument domain bounds and signature types
(... secondary notes trimmed ...)
```

```text,pane-rustc,alt
$ cargo check
error[E0271]: type mismatch resolving `<Succ<Zero> as HasEval>::__NF == Zero`
  --> vec_head_nil/src/lib.rs:24:13
   |
24 |     force::<Head<TNat::AsType, TNat::Zero, LenVec::VNil<TNat::AsType>>>();
   |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ /*[2*/expected `Zero`, found `Succ<Zero>`/*]*/
   |
   = note: expected struct `Zero`
              found struct `Succ<Zero>`
   = note: required for `du_t3::std::TNat::Zero` to implement `du_t3::IsDefEq<Succ<du_t3::std::TNat::Zero>>`
note: required for `Head<AsType, Zero, VNil<AsType>>` to implement `du_t3::HasEval`
  --> vec_head_nil/src/lib.rs:4:1
(... 18 more lines ...)
error[E0277]: `ArmVNil<AsType, Zero>` does not satisfy `HasEval`: this expression has no normal form (`__NF`)
  --> vec_head_nil/src/lib.rs:24:13
   |
24 |     force::<Head<TNat::AsType, TNat::Zero, LenVec::VNil<TNat::AsType>>>();
   |             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `ArmVNil<AsType, Zero>` is not evaluable (`HasEval`)
   |
help: the trait `du_t3::HasEval` is not implemented for `ArmVNil<AsType, Zero>`
  --> vec_head_nil/src/lib.rs:15:13
   |
15 |             LenVec::VNil<T> => !,
   |             ^^^^^^
(... 30 more lines ...)
```

</div>

#### Non-terminating recursion (`grow` / `Grow`)

<div class="dtt-flow" data-preset="matrix"
  data-col-labels="Lean 4|du-t3"
  data-row-labels="Source|Output"
  data-titles="Lean 4|du-t3|Lean 4 output|cargo du-t3 / cargo check"
  data-legend="1:Growing recursive call|2:Rejected at definition time">

```text,pane-lean
def grow : Nat → Nat
  | 0 => 0
  /*[1*/| n + 1 => grow (n + 2)/*]*/
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Grow<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            /*[1*/TNat::Succ<K: TNat::Value> => Grow<TNat::Succ<TNat::Succ<K>>>,/*]*/
        }
    }
}
```

```text,pane-term
$ lean non_term.lean
non_term.lean:1:4: error: /*[2*/fail to show termination for
  grow/*]*/
with errors
failed to infer structural recursion:
Cannot use parameter #1:
  failed to eliminate recursive application
    grow (n + 2)
```

```text,pane-dtt
$ cargo du-t3 check
error: [dtt] return expression `<__Below as du_t3::Dtt::BelowLookup</*[2*/du_t3::std::TNat::Succ<du_t3::std::TNat::Succ<K>>/*]*/>>::Ans` in `Grow` does not satisfy `du_t3::std::TNat::Expr`
 --> non_term/src/lib.rs:8:43
  |
8 |             TNat::Succ<K: TNat::Value> => Grow<TNat::Succ<TNat::Succ<K>>>,
  |                                           ^^^^
```

```text,pane-rustc,alt
$ cargo check
error[E0277]: /*[2*/`Succ<Succ<K>>` is not a structurally smaller sub-term available in `__Below`/*]*/
  --> non_term/src/lib.rs:8:13
   |
 8 |             TNat::Succ<K: TNat::Value> => Grow<TNat::Succ<TNat::Succ<K>>>,
   |             ^^^^ non-structural / potentially non-terminating recursive call rejected by `below`
   |
   = note: course-of-values `below` recursion stores answers only for structurally smaller sub-terms: make the recursive call target a strict sub-term of the scrutinee (e.g. a pattern-bound field rather than `Succ<...>` of the whole argument)
(... repeated on line 8 col 43 ...)
```

</div>

#### Working indexed `head` (`Vec.head` / `LenVec::Head`)

<div class="dtt-flow" data-preset="matrix"
  data-col-labels="Lean 4|du-t3"
  data-row-labels="Source|Output"
  data-titles="Lean 4|du-t3|Lean 4 output|cargo du-t3 / cargo check"
  data-legend="1:Total head on non-empty vector|2:Sample evaluation">

```text,pane-lean
inductive Vec (α : Type) : Nat → Type where
  | nil  : Vec α 0
  | cons : α → Vec α n → Vec α (n + 1)

/*[1*/def Vec.head : Vec α (n + 1) → α
  | .cons a _ => a/*]*/

/*[2*/#eval (Vec.cons 7 (Vec.cons 3 Vec.nil)).head/*]*/
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum LenVec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => LenVec::Value<T, N = TNat::Zero>,
        VCons<T, K: TNat::Value, Head: OfType<T>,
              Tail: LenVec::Value<T, N = K>>
            => LenVec::Value<T, N = TNat::Succ<K>>,
    }

    /*[1*/zfn Head<T: Type, K: TNat::Value,
             V: LenVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        match V as LenVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            LenVec::VNil<T> => !,
            LenVec::VCons<T, M: TNat::Value, H: OfType<T>,
                          Tail: LenVec::Value<T, N = M>> => H,
        }
    }/*]*/
}

type Sample = LenVec::VCons<
    TNat::AsType, TNat::lit!(1), TNat::lit!(7),
    LenVec::VCons<TNat::AsType, TNat::lit!(0), TNat::lit!(3),
                  LenVec::VNil<TNat::AsType>>,
>;

pub fn check() {
    fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
    /*[2*/assert_defeq::<Head<TNat::AsType, TNat::lit!(1), Sample>, TNat::lit!(7)>();/*]*/
}
```

```text,pane-term
$ lean vec_head_ok.lean
/*[2*/7/*]*/
```

```text,pane-dtt
$ cargo du-t3 check
```

```text,pane-rustc,alt
$ cargo check
```

</div>

---

## 3. DTT Rosetta Stone

| Type-Theory Concept | Lean 4 / Agda | `du-t3` Surface Syntax | Underlying Rust Trait ABI & Relationships |
|---|---|---|---|
| **Universe (`Type`)** | `Type` / `Set` | `T: Type` | Open trait `pub trait Type: HasEval {}`. Evaluated domain formers (`Dom::AsType<...>`) implement `Expr + HasEval<__NF = Self> + Type`. |
| **Checking (`x : T`)** | `x : T` | `X: OfType<T>` | `InferType: Expr { type Type: Type; }`; `Normalizes` (blanket: typed, idempotent normal form); `OfType<T: Type>: Normalizes<Type: IsDefEq<T>, __NF: InferType<Type: IsDefEq<T>>>` with blanket `impl` (subject reduction). |
| **Definitional equality (`a ≡ b`)** | `rfl` / conversion | `A := B` / `A: IsDefEq<B>` | Arity-1 `IsDefEq<Rhs: HasEval>: HasEval<__NF = Eval<Rhs>>` with blanket `impl`; both sides normalize under `HasEval::__NF` (NbE). |
| **NbE judgements (`Term` \| `Expr` \| `Value`)** | syntax / unevaluated / WHNF | transparent to users (`::Value`) | `Dom::Term` (syntax) / `Dom::Expr` (normalizing) / `Dom::Value` (sealed normal form, `HasEval<__NF = Self>`); directional index equality puts `IsDefEq` on `Term` and the user ATB on `__NF: Value<..., Idx: IsDefEq<E>>` in `Expr` positions (zero `E0284`). |
| **Inductive type** | `inductive Nat` | `zenum Nat { Zero, Succ<N: Nat::Value> }` | `formation::{seal::Sealed, Gate, AsType}`; each `intro::Ctor` implements `Sealed + Gate + Dtt::Expr<ZenumCtor> + InferType<AsType> + Intro`, deep-NbE `HasEval` (componentwise `Eval` of `OfType`/`Dom::Value` fields), canonical-only `Sealed`, no-op `Ctor__CanCall: Dtt::CanCompute`, and `Ctor__Lambda` (stateful ctors with `{ field: Ty }` also emit `pub fn new`). |
| **Indexed family (GADT)** | `inductive Vec (α : Type) : Nat → Type` | `zenum TVec<T: Type>: <N: TNat::Value> -> Type { ... }` | Each index becomes `type Idx: IdxBound;` on `intro::Intro`; `Value`/`Expr` carry directional index bounds; callers constrain via ATBs (`TVec::Value<T, N := Expr>`). |
| **Eliminator / Recursor** | `Nat.rec` | `match X as Dom::Value<...> { ... }` | Lowers to `_match_k`: `Matcher<Caps...>: Dom::elim::small::Matcher` maps each `Ctor` to nominal `Arm{Ctor}: ArmCheck + HasEval + Arm*__CanCall`; `<X as Dom::Elim>::Rec<Matcher>` selects lazily via rigid dispatch on `Dtt::Evaluator` before any arm evaluates. |
| **Motive** | `motive : Nat → Type` | Lowered into `_match_k::Motive` | `elim::{small,large}::Motive: Dtt::{Small,Large}Motive { type At<P: Elim>: Type \| LargerType; }`. `_match_k::Motive` maps every `P` to `MatchAsType` (`ExprKind::InternalType`). |
| **Large elimination** | `def T : Bool → Type` | `zfn Pick<B: TBool::Value>: Type { ... }` | `MatchKind::Large` uses `elim::large::{DefaultMotive, Matcher, SortWrap}` + `LargeInfer<SortBump>` arms, giving unconditional `impl Type` on the `zfn` expression (`SortBump`/`SortWrap`/`DefaultMotive` are `ExprKind` constructors 20–22). |
| **Course-of-values recursion** | `Nat.below` / `brecOn` / `brecOn.go` | automatic (`RecStrategy::BelowBRec`) or `pub mod below` | Every recursive `zenum` emits Lean-exact `below::{MotiveFamily, BelowLargeMatcher, Below, BRecMotive, BRecStep, BRecMatcher, BRecOnGo, BRecOn}` on `Dtt::{BelowPairType, BelowPair, BelowPairProj, BelowEntry, BelowLookup}`; non-structural recursive calls fail with `E0277` via the `BelowLookup` trap. |
| **Record / Sigma (`Σ`)** | `structure` / `record` | `zstruct Pair<A: Type, B: Type> { type Fst: OfType<A>; ... }` | Weak `Interface: Dtt::Interface` (syntactic fields, zero-`where` literals); `Data<..., I>(pub I)` newtype (`new`/`into_inner`/accessors/`Deref`/`DerefMut`) with `InferType`/`Intro` unbounded, `Elim` weak, `HasEval`/`Sealed`/`Value` ATB-strengthened; auto `AsDynTrait`; field projections `Dom::Field<...>`. |
| **First-class Pi (`Π`)** | `(x : A) → B x` | `decl zfn Sig { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;` | `Interface<TArgs...>: Dtt::PiInterface` with `Apply` GAT bounded by `intro::__Arg_k: Dtt::PiArg` carriers + `Dtt::Evaluator: intro::__ApplyWhere<...>: Dtt::PiApplyWhere`; sealed `Lambda`; `App` + `App__CanCall`/`App__LocalEval` via `Value::__PiInterface` (rigid-`F` dispatch). |
| **Pi attachment** | `fun x => f x` | `impl zfn Sig { A = TNat::AsType, B = TNat::AsType } for AddOne<N>;` | Requires at least one of `Sig` or `Target` to be local to the `program!` block; emits `impl Sig::Interface<...> for Target__Lambda` with zero repeated bounds. |
| **Pi-valued motive recursion** | recursors with changing indices (`Vec.zip`) | automatic (`RecStrategy::PiMotive`) | 1-step changing-arg `zfn`s synthesize `pub mod _pi_motive` (a full `decl zfn`); `_match_0` gets `OuterMotive`, per-arm `Step_<Ctor>` (`ExprKind::PiMotiveStep`) + `Step_<Ctor>__CanCall` + `Lam_<Ctor>` (`ExprKind::PiMotiveLam`), and `OuterMatcher` — every self-call rewrites to `_pi_motive::App<Fixed..., IH_Child, NewArgs...>` (zero self-calls). |
| **Impossible branch (`absurd`)** | `nomatch` / `()` | `VNil<T> => !` | `_match_k::ArmVNil` implements `Expr` + `InferType` + `Input` (exhaustive) while omitting `Normalizes`, `HasEval`, `ArmCheck`, and `__CanCall`. |
| **Empty type & *Ex Falso*** | `Empty.elim` / `⊥-elim` | `Void::AsType`, `Void::Absurd<T, V>` | `Void` is a full `zenum Void {}` ABI (zero ctors, zero-arm `Matcher`); `Absurd<T, V> = <Eval<V> as elim::small::Elim>::Rec<AbsurdMatcher<T>>: OfType<T>`. |
| **Unit type** | `Unit` / `⊤` | `Unit::AsType`, `Unit::Tt` | Hand-written `du_t3_core::Unit` carrying the exact expanded `zenum Unit { Tt }` ABI with `elim::{small, large}` — no special case in exhaustiveness witnesses. |
| **Typeclasses** | `class` / `instance` | Explicit `zstruct` dictionary (or paired Rust trait) | Lean 4 kernel discipline: no separate `zclass` construct; pass `D: Dict::Value<...>` explicitly. |
| **Typed holes** | `?name` / `_` | `?name` (unique per `zfn`) | `<zfn>::holes::<name>::Hole<Caps...>` implements `Expr<Hole<Owner::AsTerm, Enclosing>>` with `Enclosing: IsHoleEnclosingKind` (8 kinds incl. `Match`, `PiMotiveStep`, `BRecStepImpl`); computing arms feed `IH_*` into `Arm*__CanCall`, so holes under recursive arms see inductive hypotheses. |
| **Termination** | Structural / WF recursion | Checked automatically by `cargo-du-t3` | Recursor-first lowering (`PureIh`/`PiMotive`/`BelowBRec`) emits zero self-calls and terminates by construction; kept self-calls and mutual cycles run Lee–Jones–Ben-Amram Size-Change Termination (`checks/termination.rs`), with HIR direct supertraits preventing `E0391` on mutual `__CanCall` cycles. |
| **Reflection** | `Lean.Expr` | `du_t3::Dtt::ExprKind` + 26 `Dtt::*` markers | 30-ctor relational `zenum` + 4 sealed predicates (`IsDomainKind`, `IsMotiveKind`, `IsMatcherKind`, `IsHoleEnclosingKind`) + 26 global markers (3 sealed `Evaluator`-only, 23 blanket) + kernel `Dtt::Expr` discovered via `tcx.all_impls(Expr)` & `explicit_supertrait_def_ids`. |

---

## 4. Dependent Type Error → Stable `rustc` Error Map (76 Live UI Fixtures)

Every fixture below declares its expectation as `//! EXPECT_ERROR:` / `//! EXPECT_SUBSTRING:` / `//! EXPECT_ABSENT:` headers; `tests/fail.rs` compiles all 76 against the freshly built `du_t3` facade and asserts exact codes.

### 3.1 Inductive Types (`zenum`) & Pattern Matching (`match`)

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Non-exhaustive `match`** | **`E0046`** (substring `` `missing: Cons` `` / `` `missing: VNil` `` / `` `missing: Succ` ``) | `impl Dom::elim::small::Matcher` missing `type {Ctor}<...>` | `missing_arm_zenum.rs`, `missing_arm_vec.rs`, `missing_arm_expr_scrutinee.rs` |
| **Duplicate constructor arm** | **`E0119`** | Conflicting `Normalizes` impls on duplicated `Arm{Ctor}` | `duplicate_arm_determinism.rs` |
| **Wrong pattern field bound** | **`E0271`** + **`E0277`** | `Arm{Ctor}` bound mismatches `Matcher::{Ctor}` GAT bound | `wrong_arm_field_bound.rs` |
| **Unsatisfied cross-crate GADT arm-field ATB** | **`E0271`** (and `EXPECT_ABSENT: E0276`) | Arm ATB equality fails on `Arm{Ctor}`'s `__CanCall`/`ArmCheck` | `bad_arm_field_atb.rs` |
| **Wrong scrutinee ATB equality** | **`E0271`** | Scrutinee `Intro::N` mismatches `= Zero` | `bad_scrut_atb_vec.rs` |
| **Wrong domain scrutinee** | **`E0277`** | Scrutinee lacks `Dom::Elim` / `Dom::Value` | `bad_scrutinee_expr_type.rs` |
| **Directly evaluating `=> !` arm** | **`E0277`** (`ArmVNil`, `Normalizes`) | `Arm{Ctor}` omits `impl Normalizes` | `impossible_arm_direct_call.rs` |
| **Non-variable / unbounded / unannotated inferred scrutinee** | `compile_error!` | Scrutinee inference requires an in-scope `Dom::Value`-bounded variable (or explicit `as Dom::Value<...>`) | `inferred_match_needs_type.rs`, `inferred_match_unknown_variable.rs`, `inferred_match_unbounded_variable.rs`, `inferred_match_non_astrait_bound.rs` |
| **Missing index bound metadata (ATB)** | `compile_error!` (`missing index bound metadata`) | Indexed constructor arm lacks its index bound | `inferred_match_indexed_atb.rs`, `bad_scrut_atb_missing_bound.rs`, `mltt_external_match_missing_bound.rs` |

### 3.2 Definitional Equality, Normalization & Index Arithmetic (`IsDefEq` / `HasEval::__NF`)

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **False `IsDefEq`** | **`E0271`** (`IsDefEq`) | `<L as HasEval>::__NF != <R as HasEval>::__NF` | `nonvacuity_wrong_assert_eq.rs`, `where_assert_eq_precondition.rs`, `mltt_false_def_eq.rs` |
| **Ill-typed arm / body / nested argument** | **`E0271`** / **`E0277`** | `Arm*__CanCall::__Dtt_Arm_Out` / `_ReturnCheck::_Ret` bound violated | `mltt_bad_return.rs`, `mltt_bad_nested_arg.rs`, `mltt_bad_matrix_rows_cols.rs`, `mltt_bad_return_ctor_succ.rs` (`E0271`), `mltt_bad_return_ctor_zero.rs`, `mltt_bad_append_vcons.rs` (`E0277`), `mltt_bad_append_vcons_off_by_one.rs`, `mltt_bad_append_vnil.rs` |
| **Calling non-empty fn on `VNil` / length mismatch** | **`E0271`** (some accept `E0271 \| E0277`) | `Intro::N` index equations unsatisfiable (`Zero != Succ<K>`) | `vec_head_on_vnil.rs`, `vec_head_helper_vnil_tt.rs`, `vec_zip_mismatched_lengths.rs`, `vec_wrong_len_in_list.rs` |
| **Wrong-domain recursive self-call** | **`E0271 \| E0277`** | Self-call target domain mismatch in `__CanCall` supertraits | `mltt_wrong_domain_self_call.rs` |
| **Ill-typed `zstruct` field / Pi argument / return** | **`E0271`** / **`E0271 \| E0277`** | `Interface::Field` bound / `__Arg_k` carrier / `Apply` codomain violated | `wrong_zstruct_field_type.rs`, `pi_wrong_arg_type.rs`, `pi_wrong_return_type.rs` |

### 3.3 Course-of-Values Recursion (`below` / `BRecOn`) & Termination

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Non-structural / growing / same-size recursive call** | **`E0277`** (`not a structurally smaller sub-term`) | `<__Below as Dtt::BelowLookup<Target>>::Ans` unsatisfied — the `#[diagnostic::on_unimplemented]` trap | `mltt_below_nonterm_grow.rs`, `mltt_below_nonterm_same_size.rs`, `mltt_below_unjustified_descent.rs` |
| **Circular mutual `__CanCall` cycle** | **`E0391`** | Recursive supertrait cycle rustc itself rejects (driver SCT preempts the reportable `Ping <-> Pong` case with `[dtt]`) | `mltt_circular_loop.rs` |

### 3.4 Pi Signatures (`decl zfn` / `impl zfn`) & Sealing

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Rogue `Value` / `Gate` impl on a Pi domain** | **`E0277`** (`Sealed`) | `Value: formation::Gate` is sealed to `intro::Lambda` | `pi_rogue_canonical_gate.rs` |
| **Rogue cross-crate `Gate` / private `seal::Sealed`** | **`E0277`** (`Sealed`) / **`E0603`** (substring `` `module seal is private` ``) | `Gate: seal::Sealed` & `pub(super) mod seal` | `rogue_gate_cross_crate.rs`, `seal_path_private.rs` |

### 3.5 Records (`zstruct`), Lifetimes, `let` Blocks, `where` Clauses

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Missing required `zstruct` item** | **`E0046`** (substring `` `missing: MAX_RETRIES` `` / `` `missing: bump` ``) | `impl Dom::Interface` omits non-defaulted item | `missing_zstruct_item.rs`, `missing_zstruct_method.rs` |
| **Non-dyn method via `&dyn AsDynTrait`** | **`E0599`** | Omitted from auto-emitted `AsDynTrait` | `non_dyn_compatible_method.rs` |
| **Escaping short borrow `'a` into `'static`** | **`E0521`** (substring `` `must outlive 'static` ``) | Standard Rust borrow check on `Data<'a, ..., I>` | `lifetime_mismatch.rs` |
| **Ill-typed `let` in compute block / top-level block** | **`E0277`** (+ `EXPECT_ABSENT: E0275` on the recursive cases; pretty `Mode::Value` diff) | `_Let_d` / `Block__CanCall` `let`-bound checks directly (no solver overflow) | `bad_let_bound_direct.rs`, `bad_let_bound_in_block_match.rs`, `bad_let_bound_recursive_preemption.rs` |
| **Unsatisfied Rust `where` bound on `zfn`** | **`E0277`** (`Clone`) | Fails emitted `where` bound on `__CanCall` / `HasEval` | `where_trait_bound_precondition.rs` |
| **Malformed `where` predicate** | `compile_error!` | `where` predicates must be `Subject: Bound` | `where_bare_predicate.rs`, `where_arity2_is_def_eq_rejected.rs` |
| **Empty bound / missing tail** | `compile_error!` | Parser rejects `let X: = ...`, `zstruct type F: ;`, blocks without tails | `bad_let_empty_bound.rs`, `bad_top_let_empty_bound.rs`, `bad_top_let_missing_tail.rs`, `bad_zstruct_empty_bound.rs`, `bad_ctor_empty_bound.rs` |

### 3.6 Typed Holes, Parser & Macro Hygiene

| DTT Violation | `rustc` Error | Failing ABI Obligation | Live UI Fixture(s) |
|---|---|---|---|
| **Unfilled `?name` hole in plain `rustc`** | **`E0277`** | `Hole<Caps...>` omits `impl HasEval` (with the `cargo du-t3 list-holes` / `fill-holes` note) | `hole_named_fails_rustc.rs` |
| **Anonymous `?`, keyword hole, duplicate hole, `r#` duplicate** | `compile_error!` | `lower/holes.rs` rejection (per-`zfn` uniqueness, `r#`-normalized) | `hole_{anonymous,keyword,duplicate,raw_duplicate}_rejected.rs` |
| **`Self` outside `impl zenum\|zstruct Dom`, shadowed `impl` param, wrong `impl` target / kind** | `compile_error!` | Macro lowering / parser rejection | `self_outside_impl.rs`, `self_outside_impl_body.rs`, `impl_param_shadowed.rs`, `impl_{target_not_domain,target_other_block,unknown_target,kind_mismatch_zenum_on_zstruct,kind_mismatch_zstruct_on_zenum}.rs` |
| **Unknown top-level keyword** | `compile_error!` | Parser rejection (expected `zenum`, `zstruct`, `decl`, or `zfn`) | `bad_syntax_unknown_keyword.rs` |
| **Out-of-range literals** | `compile_error!` | `du-t3-builtins` (`MAX_LITERAL = 256`, `i < n`) | `nat_lit_too_large.rs`, `fin_lit_index_out_of_bounds.rs` |

---

## 5. `#[diagnostic::on_unimplemented]` Message Map (Pure `rustc`, No Driver)

Every kernel judgement and emitted computation trait carries a stock-rustc diagnostic attribute, so even a bare `rustc` build explains DTT failures:

| Trait | `message` (abridged) | Note highlights |
|---|---|---|
| `HasEval` | `` `{Self}` does not satisfy `HasEval`: this expression has no normal form (`__NF`) `` | Points `?name` holes at `cargo du-t3 list-holes` / `fill-holes` |
| `IsDefEq` | `` `{Self}` is not definitionally equal to `{Rhs}`: `IsDefEq` failed after normalization under `HasEval` `` | Both sides must reduce to the same normal form; hole guidance |
| `Type` | `` `{Self}` does not satisfy `Type`: this expression is not a type former `` | Types come from `AsType` formers, signatures, `Type`-bounded generics |
| `InferType` | `` `{Self}` does not satisfy `InferType`: this expression carries no inferable type `` | Hole guidance |
| `Normalizes` | `` `{Self}` does not satisfy `Normalizes`: this expression does not infer a type and evaluate to a typed idempotent normal form `` | Typed, idempotent normal form definition |
| `OfType` | `` `{Self}` does not satisfy `OfType`: the inferred type of this expression is not the target type `` | Check that the inferred type and normal form's type both reduce to the target (subject reduction) |
| `Dtt::BelowLookup` | `` `{Target}` is not a structurally smaller sub-term available in `{Self}` `` | Course-of-values `below` stores answers only for strict sub-terms |
| `formation::seal::Sealed` | `` `{Self}` cannot implement the `Sealed` trait of the `Dtt::ExprKind` meta-domain `` | Closed-world invariant |
| Emitted `Fn__CanCall` | `` cannot evaluate `{Fn}<...>` `` (per-`zfn` message) | `Value`-headed call judgement |
| Emitted `Arm*__CanCall` | per-arm "cannot evaluate arm body" messages bundling `IH_*` hypotheses | Per-arm computation carrier |
| Emitted `_Let_d` / `Block__CanCall` / `Match__CanCall` | per-layer / per-block / per-match evaluation messages | Topological-frontier + nested-match carriers |
| Emitted `App__CanCall` | `` `{Self}` does not satisfy `App__CanCall` `` | Pi application |
| Emitted `_ReturnCheck` / `ArmCheck` / `Term` / `Expr` / `Value` / `Gate` | declared-return-bound, arm-result, and NbE judgement messages | Return-bound checking + domain closure |

---

## 6. `[dtt]` Driver Diagnostics Map (20 `DiagKind` Variants)

| `DiagKind` (`snake_case`) | Phase | Underlying `rustc` Error Preempted | Structured Payload / Automated Fix |
|---|---|---|---|
| `malformed_domain` | 1 / 2A | Missing `Dtt::Elim` / `Dtt::SmallEliminator` / `Dtt::LargeEliminator`, `Block__CanCall::__Dtt_Block_Out`, or Pi-domain trait ABI violation | Rejects domains missing any mandatory uniform-ABI item |
| `missing_match_arm` | 2A (`exhaustiveness`) | `E0046` on `_match_k::Matcher` / `BRecStep` | Paste-ready missing arm snippet (`suggest_arms` + LSP quick-fix) |
| `duplicate_match_arm` | 2A (`exhaustiveness`) | `E0119` conflicting impl | Names duplicated constructor and both arm spans |
| `missing_atb` | 2A (`exhaustiveness`) | `E0277` / `E0271` / `E0275` / `E0107` | Lists every missing ATB index binding (`Idx: Bound = Scrut::Idx`) |
| `wrong_arm_constructor` | 2A (`exhaustiveness`) | `E0407` / `E0046` | Identifies domain mismatch between arm ctor and scrutinee |
| `arm_bound_mismatch` | 2A (`arm_bounds`) | `E0271` / `E0284` / `E0277` on `impl Matcher` | `expected` constructor bound vs `found` pattern bound |
| `incomplete_struct_literal` | 2A (`struct_lits`) | `E0046` on `_struct_k::Carrier` | Lists every missing non-defaulted `type`/`const`/`fn` |
| `closed_world_violation` | 2A (`closed_world`) | Rogue `InferType` forgery / `E0277` | Rejects unauthorized `InferType`, `Gate`, or `Sealed` impls across all 30 expression kinds |
| `seal_privacy` | 3 (`emitter`) | `E0603` private `seal` module | Clean explanation of domain closure |
| `non_termination` | 2A (`termination`) & 3 (`emitter` — `BelowLookup` trap) | `E0275` solver overflow / `E0277` `BelowLookup` | SCT cycle trace in `notes` (skips `?hole` edges); HIR direct supertraits keep mutual `__CanCall` cycles query-safe |
| `typed_hole` | Post-2B (`holes`) | `E0277: Hole: HasEval` | Full `HoleInfoView` + LSP quick-fixes + `fill-holes` |
| `let_bound_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `_Let_d` / `Block__CanCall` | Pretty `expected` bound vs `found` `let` RHS type |
| `scrutinee_type_mismatch` | 2B (`solver`) | `E0277` (`Elim` unsatisfied) | Pretty `expected` domain `Value` vs `found` scrutinee type |
| `struct_field_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `Interface` | Pretty `expected` field bound vs `found` RHS type |
| `return_type_mismatch` | 2B (`solver`) | `E0277` / `E0271` on `HasEval` / `ArmCheck` / `_ReturnCheck` | Pretty `expected` return bound vs `found` body/arm result |
| `value_param_def_eq` | Post-2B (`value_param_eq`) | `E0284` on `Value`-typed param `where D: IsDefEq<Rhs>` | Directs to `:=` inside `du_t3::program!`, flipped `Rhs: IsDefEq<D>`, boolean `zfn` gate (`EqNat`), or specialized `impl` |
| `assert_eq_mismatch` | 2B (`def_eq`) & 3 (`emitter`) | `E0271` on `IsDefEq` | Pretty normalized `expected` vs `found` terms under `HasEval::__NF` |
| `call_mismatch` | 2B (`solver`) & 3 (`emitter`) | `E0277` / `E0271` on `__CanCall` / `HasEval` / `ReturnCheck` / `ArmCheck` | Pretty-printed failing call or attachment obligation |
| `infer_type_mismatch` | 3 (`emitter`) | `E0271` on `InferType::Type` | Pretty-printed `AsType` mismatch |
| `solver_overflow` | 2B (`solver`) & 3 (`emitter`) | `E0275` recursion limit | Surfaces which DTT term overflowed evaluation |

### The Five Snapshot Files (`crates/cargo-du-t3/tests/snapshots/`)

| Snapshot | Locks down |
|---|---|
| `bad_let_bound_recursive_preemption.stderr` | ``[dtt] let binding `S` ... expects `Mode::Value`, but `Double<N>` has type `Nat::AsType` `` — recursive `let`-bound preempted with the pretty domain diff (raw `E0275` absent) |
| `missing_arm_vec.stderr` | ``[dtt] non-exhaustive match on `Vec` ... missing `VNil` `` + `VNil<T> => ...` help arm |
| `missing_atb_vec.stderr` | Paired `E0107` + ``[dtt] match on indexed domain `Vec` ... must explicitly bind index `N` `` with the `Vec::Value<T, N>` fix-it |
| `nonvacuity_wrong_assert_eq.stderr` | ``[dtt] definitional equality failed: expected `List::Cons<...>`, found `List::Cons<...>` `` with full normalized chains |
| `sct_mutual_cycle.stderr` | Two `[dtt] potential non-termination` errors with `cycle: Ping -> Pong -> Ping` / `Pong -> Ping -> Pong` traces |