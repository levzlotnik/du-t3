# 01 — Userspace Quickstart

Welcome to writing practical dependent-type-level Rust with **`du-t3`**. Every definition lives inside `du_t3::program! { ... }`, compiles straight into ordinary Rust traits checked by stable `rustc`, and integrates seamlessly with your runtime Rust code.

---

## 1. Setup

Add `du-t3` as your sole dependency in `Cargo.toml`:

```toml
[dependencies]
du-t3 = "0.1"
```

- By default, `du-t3` includes `du_t3::std` (`TBool`, `TNat`, `TOrdering`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`). Disable it with `default-features = false` if you only want the minimal kernel + `program!`.
- Enable `features = ["require-driver"]` if you want plain `cargo check` to fail with a friendly reminder pointing contributors to `cargo du-t3 check`.

Or let `cargo-du-t3` scaffold everything automatically:

```bash
cargo du-t3 init                        # configures an existing crate or bootstraps a new one
cargo du-t3 init --with-mcp --with-skill # also writes .mcp.json + .agents/skills/du-t3/SKILL.md
```

---

## 2. Your First `du_t3::program!`

Open any Rust module with `du_t3::setup!();`. It expands to `use ::du_t3::prelude::*;` (bringing `Expr`, `Eval`, `IsDefEq`, `Type`, `InferType`, `TypeCheck`, `Unit`, `Void`, and `Dtt` into scope) and is safe to repeat or combine with `use du_t3;`. Every module emitted by `du_t3::program!` carries its own lint allowances, so you never need `#![allow(...)]` at the crate root.

```rust
du_t3::setup!();

du_t3::program! {
    /// Peano natural numbers.
    zenum Nat {
        Zero,
        Succ<N: Nat::AsTrait>,
    }

    /// Operations and custom literal macro attached directly to `Nat`.
    impl Nat {
        pub macro_rules! lit {
            ($n:literal) => { ::du_t3::builtin_nat_lit!($n, Nat::Zero, Nat::Succ) };
        }

        /// Add `Self` and `M` by recursion on `Self`.
        zfn Add<Self, M: Nat::AsTrait>: Nat::AsTrait {
            use Nat::intro::*;
            match Self {
                Zero => M,
                Succ<K: Nat::AsTrait> => Succ<Add::Call<K, M>>,
            }
        }
    }
}

/// Compile-time definitional equality check.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

#[test]
fn two_plus_three_is_five() {
    type Two = Nat::lit!(2);
    type Three = Nat::lit!(3);
    type Five = Nat::lit!(5);
    assert_defeq::<Nat::Add::Call<Two, Three>, Five>();
}
```

---

## 3. Check & Iterate with `cargo du-t3`

Run checks and tests through `cargo du-t3` so the proactive verification pass (exhaustiveness, Size-Change Termination, closed-world sealing, pretty `[dtt]` diagnostics, and named `?name` typed holes) runs alongside `rustc`:

```bash
cargo du-t3 check
cargo du-t3 test
cargo du-t3 eval "Nat::Add::Call<Nat::lit!(2), Nat::lit!(3)>"
```

### What Happens When an Assertion Is Wrong?

Try asserting a false definitional equality — for example asserting that doubling `[0, 1, 2]` equals `[0, 1, 2]`:

```rust
/// Does NOT compile!
assert_defeq::<MapNat::Call<NatOp::Lambda<Double::AsTerm>, List012>, List012>();
```

Under `cargo du-t3 check`, `du-t3` normalizes both sides and prints the exact folded diff (preempting plain `rustc`'s `E0271`):

```text
error: [dtt] definitional equality failed: expected `List::lit![Nat::AsType; Nat::Zero, Nat::lit!(1), Nat::lit!(2)]`, found `List::lit![Nat::AsType; Nat::Zero, Nat::lit!(2), Nat::lit!(4)]`
  --> src/lib.rs:21:5
   |
21 |     assert_defeq::<MapNat::Call<NatOp::Lambda<Double::AsTerm>, List012>, List012>();
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = note: the normalized LHS and RHS under `Eval::__DttEvalOut` are not equal

error: aborting due to 1 previous error
```

---

## What to Read Next

- **[`zenum.md`](zenum.md)** — inductive types, indexed families (GADTs), constructor syntax, and `match` (including inferred scrutinees, expression scrutinees, and impossible `!` arms).
- **[`zstruct.md`](zstruct.md)** — dependent records, associated types/consts/fns, default methods, and inline struct literals.
- **[`zfn-and-pi.md`](zfn-and-pi.md)** — standalone functions, compute blocks (`{ let ...; ... }`), `decl zfn` Pi signatures, and ad-hoc attachments (`impl<...> Fn<...> as Sig<...>(...);`).
- **[`runtime-and-dyn.md`](runtime-and-dyn.md)** — stateful `Data<..., I>`, borrowed `'a` lifetimes, `AsDynTrait`, and runtime reification.
- **[`macros-and-std.md`](macros-and-std.md)** — `impl Dom { pub macro_rules! ... }` and the `du_t3::std` standard library.
- **[`patterns.md`](patterns.md)** — real-world patterns drawn from `examples/{tensor,protocol,bytecode,registry}`.
- **[`tooling.md`](tooling.md)** — `cargo-du-t3` CLI queries, named `?name` typed holes (`holes` / `fill-hole`), LSP, and 9-tool MCP server.
