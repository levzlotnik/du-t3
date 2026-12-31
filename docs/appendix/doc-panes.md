# Doc Panes Gallery & Authoring Reference

This page demonstrates every preset, pane kind, and interactive mode provided by `docs/theme/lowering-panes.{js,css}`. Every compiler error, `cargo du-t3` output, macro expansion, Lean 4 check, and runtime result below was captured directly from `rustc 1.99.1`, `cargo-du-t3 0.1.1`, and Lean `4.29.1`.

Hover any colored region (or legend pill) to highlight its counterparts across all panes. Click to pin a highlight, press `Esc` to clear, or use **Stack** on narrow screens.

---

## 1. `why` — Code | `cargo check` | `cargo du-t3 check`

For errors involving `assert_defeq`, `rustc` prints deeply expanded `Succ<Succ<...>>` types and points into `du_t3_core::assert_defeq`. `cargo du-t3 check` folds both sides back into literals and underlines the call directly.

<div class="dtt-flow" data-preset="why" data-legend="1:LHS expression|2:RHS expected|3:Error location">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

/// Two plus three is not four, and `rustc` knows it.
pub fn arithmetic() {
    /*[3*/assert_defeq::<
        /*[1*/TNat::Add<TNat::lit!(2), TNat::lit!(3)>/*]*/,
        /*[2*/TNat::lit!(4)/*]*/,
    >()/*]*/;
}
```

```text,pane-dtt
error: [dtt] definitional equality failed: expected `/*[2*/du_t3::std::TNat::lit!(4)/*]*/`, found `/*[1*/du_t3::std::TNat::lit!(5)/*]*/`
 --> src/lib.rs:6:5
  |
6 |     /*[3*/assert_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>()/*]*/;
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  |
  = note: the normalized LHS and RHS are not equal

error: aborting due to 1 previous error
```

```text,pane-rustc,alt
error[E0271]: type mismatch resolving `<Succ<_> as HasEval>::__NF == Succ<_>`
  --> src/lib.rs:6:20
   |
 6 | ...rt_defeq::<TNat::Add<TNat::lit!(2), TNat::lit!(3)>, TNat::lit!(4)>();
   |               ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ expected `Succ<Succ<Succ<Succ<Succ<Zero>>>>>`, found `Succ<Succ<Succ<Succ<Zero>>>>`
   |
   = note: expected struct `Succ<Succ<Succ<Succ<Succ<Zero>>>>>`
              found struct `Succ<Succ<Succ<Succ<Zero>>>>`
   = note: required for `Add<Succ<Succ<Zero>>, Succ<_>>` to implement `IsDefEq<Succ<Succ<Succ<Succ<Zero>>>>>`
note: required by a bound in `du_t3::assert_defeq`
  --> crates/du-t3-core/src/lib.rs:97:30
   |
97 | pub const fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
   |                              ^^^^^^^^^^ required by this bound in `assert_defeq`
   = note: the full name for the type has been written to '...long-type.txt'
   = note: consider using `--verbose` to print the full type name to the console

For more information about this error, try `rustc --explain E0271`.
error: could not compile `check` (lib) due to 1 previous error
```

</div>

---

## 2. `check` — Code (with Broken / Fixed toggle) | `cargo du-t3 check`

Adding `alt` to a fenced code block merges it into the previous pane as a segmented toggle button. Here, pane 1 switches between the missing-arm version and the fixed version.

<div class="dtt-flow" data-preset="check" data-titles="Broken / Fixed|cargo du-t3 check" data-legend="1:Function name|2:Match missing VNil|3:Suggested fix">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Length of a vector, forgetting the `VNil` arm.
    zfn /*[1*/BadLen/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
        use TVec::intro::*;
        /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
        }/*]*/
    }
}
```

```rust,pane-surface,alt
du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Length of a vector, covering both arms.
    zfn /*[1*/Len/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
        use TVec::intro::*;
        /*[2*/match V as TVec::Value<T, N: TNat::Value = V::N> {
            /*[3*/VNil<T> => TNat::Zero,/*]*/
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => TNat::Zero,
        }/*]*/
    }
}
```

```text,pane-dtt
error: [dtt] non-exhaustive match on `du_t3::std::TVec` in `/*[1*/BadLen/*]*/`: missing `VNil`
 --> src/lib.rs:6:9
  |
6 |     zfn /*[1*/BadLen/*]*/<T: Type, V: TVec::Value<T>>: TNat::Value {
  |         ^^^^^^
  |
  = help: add the missing arm(s):
              /*[3*/du_t3::std::TVec::VNil<T> => .../*]*/

error: aborting due to 1 previous error
```

</div>

---

## 3. `compute` — Definition | Reduction Trace | Runtime

The `eval` pane formats `⟶` arrows, inline `--` captions, and `⟦redex⟧` highlights for each reduction step.

<div class="dtt-flow" data-preset="compute" data-legend="1:Base case (Nil)|2:Recursive arm (Cons)|3:Shape input|4:Runtime result">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::{TList, TNat};

du_t3::program! {
    extern TNat::Mul is zfn;

    /// Multiply all dimensions of a tensor shape.
    zfn Numel<S: TList::Value<TNat::AsType>>: TNat::Value {
        use TList::intro::*;
        match S {
            /*[1*/Nil<TNat::AsType> => TNat::lit!(1)/*]*/,
            /*[2*/Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                TNat::Mul<Head, Numel<Tail>>/*]*/,
        }
    }
}

/*[3*/type Shape = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)];/*]*/

fn main() {
    assert_defeq::<Numel<Shape>, TNat::lit!(6)>();
    /*[4*/let n = TNat::to_usize::<Numel<Shape>>();
    println!("Numel<[2, 3]> = {n}");
    println!("buffer of {n} f32 = {} bytes", n * size_of::<f32>());/*]*/
}
```

```text,pane-eval
Numel</*[3*/[2, 3]/*]*/>
  ⟶ /*[2*/⟦TNat::Mul<2, Numel<[3]>>⟧/*]*/  -- Cons(2, [3])
  ⟶ /*[2*/TNat::Mul<2, ⟦TNat::Mul<3, Numel<[]>>⟧>/*]*/  -- Cons(3, [])
  ⟶ /*[1*/TNat::Mul<2, TNat::Mul<3, ⟦1⟧>>/*]*/  -- Nil => 1
  ⟶ TNat::Mul<2, ⟦3⟧>  -- 3 * 1 = 3
  ⟶ /*[4*/lit!(6)/*]*/  -- 2 * 3 = 6
```

```text,pane-run
$ cargo run -q
/*[4*/Numel<[2, 3]> = 6
buffer of 6 f32 = 24 bytes/*]*/
```

</div>

---

## 4. `interop` — Inside `program!` | Plain Rust | Call Site

Inside `du_t3::program!`, users write `::Value` and `:=`. The macro lowers those bounds into the plain-Rust `::Expr`, `IsDefEq`, and `Dtt::Evaluator: Fn__CanCall<...>` obligations shown in the middle pane.

<div class="dtt-flow" data-preset="interop" data-legend="1:Value vs Expr bound|2:Equality (:= vs IsDefEq)|3:Synthesized __CanCall|4:Call site">

```rust,pane-surface
du_t3::program! {
    pub fn reshape<S, S2>(buf: Vec<f32>) -> Vec<f32>
    where
        S: TList::Value<TNat::AsType>,
        S2: TList::Value<TNat::AsType>,
        /*[1*/Numel<S>: TNat::Value,
        Numel<S2>: TNat::Value,/*]*/
        /*[2*/Numel<S> := Numel<S2>,/*]*/
    {
        buf
    }
}
```

```rust,pane-rust
pub fn reshape_plain<S, S2>(buf: Vec<f32>) -> Vec<f32>
where
    S: TList::Value<TNat::AsType>,
    S2: TList::Value<TNat::AsType>,
    /*[1*/Numel<S>: TNat::Expr,
    Numel<S2>: TNat::Expr,/*]*/
    /*[2*/Numel<S>: IsDefEq<Numel<S2>>,/*]*/
    /*[3*/Dtt::Evaluator: Numel__CanCall<S> + Numel__CanCall<S2>,/*]*/
{
    buf
}
```

```rust,pane-rust
type S2x3 = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)];
type S3x2 = TList::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(2)];
type S2x4 = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4)];

fn main() {
    let buf = vec![0.0_f32; 6];
    /*[4*/let out = reshape::<S2x3, S3x2>(buf);/*]*/
    assert_eq!(out.len(), 6);

    // Rejected (E0271: 6 != 8):
    // reshape::<S2x3, S2x4>(out);
}
```

</div>

---

## 5. `record` — `zstruct` Declaration | `impl Dom::Interface` | Usage

Every `zstruct` splits cleanly across declaration, concrete witness implementation, and type-indexed / object-safe `dyn` usage.

<div class="dtt-flow" data-preset="record" data-legend="1:Params & lifetime|2:peer()|3:sent_count() & push_frame()|4:Default status()">

```rust,pane-surface
du_t3::program! {
    zstruct Transport/*[1*/<'a, S: State::Value>/*]*/ {
        /*[2*/fn peer(&self) -> &'a str;/*]*/
        /*[3*/fn sent_count(&self) -> usize;
        fn push_frame(&mut self, frame: String);/*]*/
        /*[4*/fn status(&self) -> String {
            format!("{} ({} frames)", self.peer(), self.sent_count())
        }/*]*/
    }
}
```

```rust,pane-rust
struct MemTransport<'a> {
    peer: &'a str,
    frames: Vec<String>,
}

impl/*[1*/<'a, S: State::Value>/*]*/ Transport::Interface/*[1*/<'a, S>/*]*/
    for MemTransport<'a>
{
    /*[2*/fn peer(&self) -> &'a str { self.peer }/*]*/
    /*[3*/fn sent_count(&self) -> usize { self.frames.len() }
    fn push_frame(&mut self, frame: String) {
        self.frames.push(frame);
    }/*]*/
    // `status` is inherited from the zstruct default.
}
```

```rust,pane-rust
fn inspect/*[1*/<'a, S: State::Value>/*]*/(
    items: &[&dyn Transport::AsDynTrait/*[1*/<'a, S>/*]*/],
) -> Vec<String> {
    items.iter().map(|t| /*[4*/t.status()/*]*/).collect()
}

fn main() {
    use Transport::AsDynTrait as _;
    type OpenTwo = State::Ready<TNat::lit!(2)>;

    let mut conn: Transport::Data<'_, /*[1*/OpenTwo/*]*/, _> =
        Transport::Data::new(MemTransport {
            peer: "peer-a.local",
            frames: Vec::new(),
        });
    /*[3*/conn.push_frame("hello".into());/*]*/
    assert_eq!(/*[2*/conn.peer()/*]*/, "peer-a.local");
    assert_eq!(inspect::<OpenTwo>(&[&conn]),
               vec!["peer-a.local (1 frames)"]);
}
```

</div>

---

## 6. `pi` — `decl zfn` | `impl zfn` | Call Site

Follow how uniform type arguments (`{ ... }`), value arguments (`< ... >`), and the generated `__Lambda` handle line up across a higher-order function.

<div class="dtt-flow" data-preset="pi" data-legend="1:Uniform type args {..}|2:Value arg <..>|3:Return type|4:__Lambda handle">

```rust,pane-surface
du_t3::program! {
    extern TFn is decl zfn;
    use TNat::Add is zfn;

    decl zfn NatOp {} /*[2*/<N: TNat::Value>/*]*/ -> /*[3*/TNat::Value/*]*/;

    zfn /*[4*/Double/*]*//*[2*/<N: TNat::Value>/*]*/: /*[3*/TNat::Value/*]*/ {
        Add<N, N>
    }

    zfn AddOne<N: TNat::Value>: TNat::Value {
        Add<TNat::lit!(1), N>
    }

    zfn Twice<F: NatOp::Value, N: TNat::Value>: TNat::Value {
        NatOp::App<F, NatOp::App<F, N>>
    }
}
```

```rust,pane-surface
du_t3::program! {
    // Attach `Double` to the local `NatOp` signature:
    impl zfn NatOp {} for /*[4*/Double/*]*/<N>;
    impl zfn NatOp {} for AddOne<N>;

    // Attach `Double` to the stdlib `TFn` signature:
    impl zfn TFn /*[1*/{ A = TNat::AsType, B = TNat::AsType }/*]*/
        for /*[4*/Double/*]*/<X>;
}
```

```rust,pane-rust
type QuadFive = Twice<
    NatOp::Lambda</*[4*/Double__Lambda/*]*/>,
    /*[2*/TNat::lit!(5)/*]*/,
>;
assert_eq!(TNat::to_usize::<QuadFive>(), 20);

type Doubled = TList::Map<
    /*[1*/TNat::AsType/*]*/,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
    /*[1*/TNat::AsType/*]*/,
    TFn::Lambda</*[1*/TNat::AsType, TNat::AsType/*]*/, /*[4*/Double__Lambda/*]*/>,
>;
assert_defeq::<
    Doubled,
    TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4), TNat::lit!(6)],
>();
```

</div>

---

## 7. `holes` — Source with `?holes` | `cargo du-t3` (Inspect / Raw `rustc` toggle) | Filled

Pane 2 toggles between `cargo du-t3 inspect-hole Step::lhs` and the raw `rustc` output (auto-collapsed) for the same unfinished file.

<div class="dtt-flow" data-preset="holes" data-titles="Unfinished|inspect-hole / Raw rustc (455 lines)|Filled" data-legend="1:?base|2:?lhs|3:In-scope B & P|4:Indirect obligation">

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    zfn Step<A: TNat::Value, /*[3*/B: TNat::Value/*]*/>: TNat::Value {
        match A {
            TNat::Zero => /*[1*/?base/*]*/,
            TNat::Succ</*[3*/P: TNat::Value/*]*/> => /*[4*/TNat::Add</*[2*/?lhs/*]*/, B>/*]*/,
        }
    }
}
```

```text,pane-term
$ cargo du-t3 inspect-hole Step::lhs
/*[2*/?lhs (Step::lhs)/*]*/ at src/lib.rs:10
  site (match_arm): /*[4*/du_t3::std::TNat::Add<?lhs, B>/*]*/
  direct:   du_t3::std::TNat::Value
  indirect:
    - /*[4*/du_t3::std::TNat::Add<?lhs, B>: Normalizes/*]*/
  context:
    - /*[3*/B: du_t3::std::TNat::Value/*]*/
    - /*[3*/P: du_t3::std::TNat::Value/*]*/
  in scope: /*[3*/B, P/*]*/
  ctors:    du_t3::std::TNat::Zero, du_t3::std::TNat::Succ<?n>
  zfns:     Step<?a, ?b>, TNat::Add<?self, ?m>, ...
```

```text,pane-rustc,alt
error[E0277]: `base::Hole<B>` cannot implement the `Sealed` trait of the `TNat` domain: DTT domains are closed to external implementors
   --> src/lib.rs:4:1
    |
  4 | / du_t3::program! {
  5 | |     extern TNat::Add is zfn;
  6 | |
  7 | |     zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
...   |
 13 | | }
    | |_^ `Sealed` is closed to types outside the `TNat` domain
    |
help: the trait `du_t3::std::TNat::formation::seal::Sealed` is not implemented for `base::Hole<B>`
   --> src/lib.rs:9:28
    |
  9 |             TNat::Zero => /*[1*/?base/*]*/,
    |                            ^^^^
    = note: only this domain's constructors are `Sealed`, preserving the DTT closed-world invariant
help: the following other types implement trait `du_t3::std::TNat::formation::seal::Sealed`
   --> crates/du-t3/src/std/t_nat.rs:7:1
    |
  7 | // du_t3_macros::program! {
 12 | ||     zenum TNat {
 13 | ||         Zero,
    | ||____________^ `du_t3::std::TNat::Zero`
144 | |  }
    | |__^ `Succ<N>`
    = note: required for `<Evaluator as ArmZero__CanCall<B>>::__Dtt_Arm_Out` to implement `du_t3::std::TNat::formation::Gate`
    = note: required for `<Evaluator as ArmZero__CanCall<B>>::__Dtt_Arm_Out` to implement `du_t3::std::TNat::Value`
note: required by a bound in `ArmZero__CanCall::__Dtt_Arm_Out`
   --> src/lib.rs:7:47
    |
  7 |       zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
    |  _______________________________________________^
  8 | |         match A {
  9 | |             TNat::Zero => ?base,
    | |___________________________^ required by this bound in `ArmZero__CanCall::__Dtt_Arm_Out`
    = note: this error originates in the macro `du_t3::program`
(... 12 more errors in the full 455-line rustc output ...)
```

```rust,pane-surface
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    zfn Step<A: TNat::Value, /*[3*/B: TNat::Value/*]*/>: TNat::Value {
        match A {
            TNat::Zero => /*[1*/B/*]*/,
            TNat::Succ</*[3*/P: TNat::Value/*]*/> => /*[4*/TNat::Add</*[2*/Step<P, B>/*]*/, B>/*]*/,
        }
    }
}
```

</div>

---

## 8. `lowering` + Guided Stepper (`data-steps`)

Adding `data-steps` turns any flow into a prev/next guided tour (also supports Left/Right arrow keys when focused). The emitted Rust below is trimmed from `cargo rustc -- -Zunpretty=expanded` on `Step`.

<div class="dtt-flow" data-preset="lowering"
  data-legend="1:zfn root|2:Outer match|3:Zero arm|4:Succ arm + IH"
  data-steps="1:Step lowers to a struct plus a hidden __du_t3_compute_Step module with a __CanCall trait.|2:Matching A generates a nested _match_0 module and dispatches via <A as TNat::Elim>::Rec.|3:The Zero arm becomes ArmZero<B> and returns B directly.|4:The Succ arm bundles the recursive Step__CanCall and TNat::Add__CanCall bounds onto ArmSucc__CanCall.">

```rust,pane-surface
du_t3::program! {
    extern TNat::Add is zfn;

    /*[1*/zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value/*]*/ {
        /*[2*/match A {
            /*[3*/TNat::Zero => B,/*]*/
            /*[4*/TNat::Succ<P: TNat::Value> =>
                TNat::Add<Step<P, B>, B>,/*]*/
        }/*]*/
    }
}
```

```rust,pane-lowered
/*[1*/pub struct Step<A, B>(...);
pub mod __du_t3_compute_Step {
    pub trait __CanCall<A: TNat::Value, B: TNat::Value>
        : Dtt::CanCompute
    {
        type __Dtt_Out: TNat::Value;
    }/*]*/
    /*[2*/impl<A: TNat::Value, B: TNat::Value> __CanCall<A, B>
        for Dtt::Evaluator
    where
        <A as TNat::Elim>::Rec<_match_0::Matcher<B>>
            : HasEval<__NF: TNat::Value>,
    { ... }

    pub mod _match_0 {
        pub struct Matcher<B>(...);
        impl<B: TNat::Value> TNat::Matcher for Matcher<B> {
            type Zero = ArmZero<B>;
            type Succ<P: TNat::Value, IH_P> = ArmSucc<B, P, IH_P>;
        }/*]*/
        /*[3*/pub struct ArmZero<B>(...);
        impl<B: TNat::Value> ArmZero__CanCall<B> for Dtt::Evaluator {
            type __Dtt_Arm_Out = B;
        }/*]*/
        /*[4*/pub struct ArmSucc<B, P, IH_P>(...);
        pub trait ArmSucc__CanCall<B: TNat::Value, P: TNat::Value>
            : Dtt::CanCompute
            + Step__CanCall<P, B>
            + TNat::Add__CanCall<Step__LocalEval<Self, P, B>, B>
        {
            type __Dtt_Arm_Out: TNat::Value;
        }/*]*/
    }
}
```

```text,pane-ir
/*[1*/ZfnId(Step)  [ExprKind::ZfnApp]
  params: (A: TNat, B: TNat) -> TNat
  can_call: Step::__CanCall/*]*/
  └─ /*[2*/MatchId(_match_0)  [scrut = A : TNat]
       ├─ /*[3*/Arm(Zero)
       │    carrier: ArmZero<B>
       │    body: B/*]*/
       └─ /*[4*/Arm(Succ(P), ih: [IH_P])
            carrier: ArmSucc<B, P, IH_P>
            calls: [Step<P, B>, TNat::Add<_, B>]/*]*//*]*/
```

</div>

---

## 9. `rosetta` — Lean 4 | `du-t3` | Emitted Rust

For type-theory readers comparing `du-t3` directly against Lean 4 (`v4.29.1`). Both snippets print `7`.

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

---

## Live `pipeline` — Auto-Populated by `tools/mdbook_analysis.py`

Adding `data-analyze` to a `dtt-flow` block runs `cargo du-t3 analysis` against the `pane-surface` snippet during `mdbook build` (cached by content hash under `target/book-analysis/`), populating `expanded.rs`, `macro.json`, `abi.json`, and `dtt.json` automatically:

<div class="dtt-flow" data-preset="pipeline" data-analyze data-stages="macro,expanded,abi,dtt" data-max-lines="120">

```rust,pane-surface
zenum Switch {
    On,
    Off,
}
```

</div>
