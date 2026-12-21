<div align="center">

<img src="docs/assets/du-t3-mascot.png" alt="du-t3 mascot — a vacationing crustacean clearing compile-time customs with a DU-T³ duty-free bag" width="220" />

# `du-t3`

**Dependent Uniform Type Theory in Traits**
*(pronounced "duty-free" — checked at compile time, zero runtime baggage)*

[![rustc](https://img.shields.io/badge/rustc-1.99.1-E4572E?style=flat-square)](rust-toolchain.toml)
[![edition](https://img.shields.io/badge/edition-2024-1B263B?style=flat-square)](Cargo.toml)
[![license](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-1B998B?style=flat-square)](LICENSE-MIT)
[![no syn](https://img.shields.io/badge/macros-zero%20syn-415A77?style=flat-square)](crates/du-t3-macros)
[![solver](https://img.shields.io/badge/solver-default%20%2B%20--Znext--solver-F4A261?style=flat-square)](.github/workflows/ci.yml)

<br />

<img src="docs/assets/pipeline.svg" alt="du_t3::program! lowers to Rust traits verified by rustc and reflected by cargo-du-t3" width="840" />

</div>

---

## Practical Dependent Types for Stable Rust

`du-t3` embeds a dependent type layer directly inside Rust where **`rustc`'s own trait solver is the sole soundness kernel**. The `du_t3::program!` proc-macro lowers four surface constructs (`zenum`, `zstruct`, `decl zfn`, `zfn`, plus module-attached `impl Dom { ... }` and ad-hoc Pi attachments) into a uniform `{formation, intro, elim, conv}` trait ABI — zero custom type checker, 100% stable library crates, and zero runtime overhead.

- **Built for real Rust engineering, not theorem proving**: Formal theorem proving (`Eq`, `Not`, `Decidable`) is an explicit non-goal (parked in [`IDEAS.md`](IDEAS.md)). `du-t3` focuses on compile-time computation, indexed data structures (`TVec`, `TFin`), protocol typestates, checked bytecode/tensors/schemas, borrowed `'a` records, and dyn-compatible runtime dispatch (`AsDynTrait`).
- **One facade dependency (`du-t3`)**: Add `du-t3`, write `du_t3::setup!();`, and drop `du_t3::program! { ... }` directly alongside ordinary Rust code — no crate-level `#![allow(...)]` required, and `use du_t3::std::*;` never shadows Rust's prelude `Vec`, `Option`, or `Result`.
- **First-class interactive DX (`cargo-du-t3`)**: A single `rustc_private` companion binary preempts raw trait-solver noise with crisp `[dtt]` diagnostics, Size-Change Termination (SCT), closed-world sealing, named `?name` typed holes, speculative `fill-hole`, full-block `eval`, an LSP server, and a 10-tool MCP server for AI coding agents.

---

## A 25-Line Taste

```rust
du_t3::setup!();
use du_t3::std::*;

du_t3::program! {
    /// Multiply all dimensions of a type-level tensor shape `S: TList<TNat>`.
    zfn Numel<S: TList::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TList::intro::*;
        match S as TList::AsTrait<TNat::AsType> {
            Nil<TNat::AsType> => TNat::lit!(1),
            Cons<TNat::AsType, Head: TNat::AsTrait, Tail: TList::AsTrait<TNat::AsType>> =>
                TNat::Mul::Call<Head, Numel::Call<Tail>>,
        }
    }
}

/// Zero-copy reshape: only compiles when `Numel<S>` equals `Numel<S2>` definitionally.
pub fn reshape<S, S2>(buf: Vec<f32>) -> Vec<f32>
where
    S: TList::AsTrait<TNat::AsType>,
    S2: TList::AsTrait<TNat::AsType>,
    Numel::App<S>: IsDefEq<Numel::App<S2>>,
{
    buf
}
```

At compile time, `reshape::<TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)], TList::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(2)]>(v)` compiles to a no-op move — while reshaping `2 × 3` into `2 × 4` is rejected by `rustc` (`E0271`) and surfaced cleanly by `cargo du-t3 check`.

---

## Explore More Features

<details>
<summary><strong>1. Indexed GADTs (<code>TVec</code> / <code>TFin</code>) &amp; Large Elimination</strong></summary>

Inductive families carry varying indices via Associated Type Bounds (`: <Indices...> -> Type`), and functions can compute `Type`s directly:

```rust
du_t3::setup!();
use du_t3::std::*;

du_t3::program! {
    /// Length-indexed vectors: `VNil` fixes `N = Zero`, `VCons` fixes `N = Succ<K>`.
    zenum Vec<T: Type>: <N: TNat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = TNat::Zero>,
        VCons<T, K: TNat::AsTrait, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = K>>
            => Vec::AsTrait<T, N = TNat::Succ<K>>,
    }

    /// Safe `Head` — calling on `VNil` is a compile-time error; the `VNil` arm is `!`.
    zfn Head<T: Type, K: TNat::AsTrait, V: Vec::AsTrait<T, N = TNat::Succ<K>>>: TypeCheck<T> {
        use Vec::intro::*;
        match V as Vec::AsTrait<T, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<T> => !,
            VCons<T, M: TNat::AsTrait, H: TypeCheck<T>, Tail: Vec::AsTrait<T, N = M>> => H,
        }
    }

    /// Large elimination: compute a type from a boolean.
    zfn PickType<B: TBool::AsTrait, T: Type, F: Type>: Type {
        match B {
            TBool::True => T,
            TBool::False => F,
        }
    }
}
```

</details>

<details>
<summary><strong>2. First-Class Pi Signatures (<code>decl zfn</code>) &amp; Ad-Hoc Attachments</strong></summary>

`zfn` definitions are completely decoupled from higher-order signatures. Any standalone `zfn` (even from an upstream crate, or partially applied) can be attached to any compatible `decl zfn` signature after the fact:

```rust
du_t3::setup!();
use du_t3::std::{TList, TNat, TFn};

du_t3::program! {
    /// Standalone function — knows nothing about `TFn` or `NatOp`.
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Add::Call<N, N>
    }

    /// First-class unary endomorphism signature on `TNat`.
    decl zfn NatOp<N: TNat::AsTrait>: TNat::AsTrait;

    /// Attach `Double` to `NatOp` and to the standard library's `TFn`.
    impl<N: TNat::AsTrait> Double<N> as NatOp(N);
    impl<X: TypeCheck<TNat::AsType>> Double<X> as TFn<A = TNat::AsType, B = TNat::AsType>(X)
    where
        X: TNat::AsTrait;

    /// Named partial application: fix the first argument of `TNat::Add` to `1`.
    impl<N: TNat::AsTrait> AddOne = TNat::Add<TNat::lit!(1), N> as NatOp(N);
}

/// Apply `Double` across a type-level list using `TList::Map`:
type Doubled = TList::Map::Call<
    TNat::AsType,
    TNat::AsType,
    TFn::Lambda<TNat::AsType, TNat::AsType, Double::AsTerm>,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
>;
```

</details>

<details>
<summary><strong>3. Stateful Runtime Records, Lifetimes (<code>'a</code>) &amp; <code>AsDynTrait</code></strong></summary>

`zstruct` bridges type-level indices and ordinary stateful Rust seamlessly — with borrowed `'a` lifetimes, `Data<..., Inner>` newtypes (`Deref`/`DerefMut`), default methods, and an automatically generated object-safe `AsDynTrait`:

```rust
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum Phase { Handshake, Open, Closed }

    zenum State: <P: Phase::AsTrait, Credits: TNat::AsTrait> -> Type {
        Init => State::AsTrait<P = Phase::Handshake, Credits = TNat::Zero>,
        Ready<C: TNat::AsTrait> => State::AsTrait<P = Phase::Open, Credits = C>,
        Done => State::AsTrait<P = Phase::Closed, Credits = TNat::Zero>,
    }

    /// Borrowed stateful transport record — automatically emits
    /// `Transport::Data<'a, S, I>` and object-safe `Transport::AsDynTrait<'a, S>`.
    zstruct Transport<'a, S: State::AsTrait> {
        fn peer(&self) -> &'a str;
        fn send_bytes(&mut self, frame: &str);
    }
}
```

</details>

<details>
<summary><strong>4. Named Typed Holes (<code>?name</code>) &amp; Interactive Refinement</strong></summary>

Drop named holes (`?base`, `?step`, `?lhs`, …) anywhere in a `zfn` body, match arm, scrutinee, `let` binding, or `zstruct` literal, then inspect obligations and apply verified fills via CLI, LSP quick-fixes, or MCP:

```rust
du_t3::program! {
    zfn Step<A: TNat::AsTrait, B: TNat::AsTrait>: TNat::AsTrait {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::AsTrait> => TNat::Add::Call<?lhs, B>,
        }
    }
}
```

```bash
# Inspect inferred direct + indirect obligations, local context, and solver-verified suggestions
cargo du-t3 holes --json

# Progressively refine or fill a hole (dry-run by default; --apply writes only if it typechecks)
cargo du-t3 fill-hole Step::lhs "TNat::Succ<?rest>" --json
cargo du-t3 fill-hole Step::lhs "P" --apply
```

</details>

---

## Real-World Showcases (`examples/`)

Every showcase crate depends solely on `du-t3`, compiles warning-free with zero `#![allow(...)]`, and includes runtime tests, `compile_fail` doctests, and full `cargo-du-t3` verification:

| Showcase | What It Proves at Compile Time | Key Constructs |
|---|---|---|
| [`examples/tensor`](examples/tensor/src/lib.rs) | Shape-checked `DenseTensor` (`matmul`, `transpose`, zero-copy `reshape` via `Numel`) | `TList<TNat>`, `IsDefEq`, stateful `TensorBuf` + `AsDynTrait` |
| [`examples/protocol`](examples/protocol/src/lib.rs) | Phase- and credit-indexed borrowed `Conn<'a, S>` preventing sends without credits or after close | Two-index GADT `State`, `'a` lifetimes, `Transport::AsDynTrait<'a, S>` |
| [`examples/bytecode`](examples/bytecode/src/lib.rs) | Stack-depth-verified bytecode `Chunk<Code>` preventing stack underflow and unbalanced `eval_closed` | Dependent `Seq<A, B: Instr::AsTrait<In = A::Out>>`, `OpCount`, `IsBalanced` |
| [`examples/registry`](examples/registry/src/lib.rs) | Schema-indexed `TableRegistry<S>` with `TFin`-checked column access and `RowWidth` computation | `TVec<ColSpec, N>`, `TFin`, `Vec<Box<dyn ColSpec::AsDynTrait>>` |

---

## Quickstart

### 1. Add `du-t3` to `Cargo.toml`[^require-driver]

```toml
[dependencies]
du-t3 = "0.1"
```

### 2. Install & verify `cargo-du-t3` (Linux / macOS)

The library crates are 100% stable Rust. To run the proactive verification pass, typed-hole engine, LSP, and MCP server, install `cargo-du-t3` against the pinned `rustc 1.99.1` toolchain (with `rustc-dev` and `rust-src` components):

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3 --features driver
cargo du-t3 doctor
cargo du-t3 init --with-mcp --with-skill   # optional: .mcp.json + Agent Skill
```

### 3. Daily workflow

```bash
cargo du-t3 check                          # full rustc + Phase 2A/2B/3 verification
cargo du-t3 test                           # tests + compile_fail doctests under driver
cargo du-t3 holes --json                   # inspect named ?name typed holes
cargo du-t3 fill-hole Fn::hole "Expr" --apply
cargo du-t3 eval "{ let A: TNat::AsTrait = TNat::lit!(2); TNat::Add::Call<A, A> }"
cargo du-t3 check-eq "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>" "TNat::lit!(5)"
cargo du-t3 show-definition MyZfn
cargo du-t3 lsp                            # stdio Language Server (hover, inlay hints, hole quick-fixes)
cargo du-t3 mcp --project-dir .            # stdio 10-tool MCP server for AI agents
```

---

## Documentation Map

Full documentation lives in [`docs/`](docs/README.md) (also buildable as a searchable site with `mdbook build`):

| Section | Audience | Topics Covered |
|---|---|---|
| **[Part I — Getting Started](docs/01-getting-started/installation.md)** | New users | Installation, `cargo-du-t3` setup, first `du_t3::program!`, userspace mental model (`AsType` vs `AsTrait`, `App` vs `Call`, `TypeCheck<T>`) |
| **[Part II — The `du_t3::program!` Language](docs/02-language/zenum.md)** | Application & library authors | `zenum` (GADTs & stateful constructors), `zstruct` (GATs, defaults, inline literals), `zfn` & compute blocks, `decl zfn` Pi signatures & attachments, runtime `'a` / `AsDynTrait`, `du_t3::std` & domain macros |
| **[Part III — Practical Patterns & Showcases](docs/03-patterns-and-examples/patterns.md)** | Rust engineers | Six reusable DTT design patterns + full multi-file walkthroughs of `examples/tensor` and `examples/registry` |
| **[Part IV — Tooling & Interactive Workflows](docs/04-tooling/cli.md)** | Humans & AI agents | `cargo-du-t3` CLI wrapper & queries, `?name` typed-hole refinement (`holes` / `fill-hole`), LSP server, 10-tool MCP server, troubleshooting |
| **[Part V — Internals & Architecture](docs/05-internals/foundations.md)** | Type theorists & contributors | Five consolidated reference chapters: Kernel & Foundations, Zero-`syn` Macro Compiler, `du-t3-driver` DX Stack, Lean/Agda Rosetta Stone & Error Maps (58 UI fixtures), and System Architecture & Testing |

---

## License

Dual-licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT), at your option.

[^require-driver]: Optionally enable `features = ["require-driver"]` on `du-t3` so plain `cargo check` fails with a one-line reminder pointing contributors to `cargo du-t3 check`.
