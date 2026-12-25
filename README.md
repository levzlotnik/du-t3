<div align="center">

<img src="docs/assets/du-t3-mascot.png" alt="du-t3 mascot — a vacationing crustacean clearing compile-time customs with a DU-T³ duty-free bag" width="220" />

# `du-t3`

**Dependent Uniform Type Theory in Traits**
*(pronounced "duty-free" — checked at compile time, zero runtime baggage)*

[![book](https://img.shields.io/badge/docs-du--t3%20Book-2A9D8F?style=flat-square)](https://levzlotnik.github.io/du-t3/)
[![rustc](https://img.shields.io/badge/rustc-1.99.1-E4572E?style=flat-square)](rust-toolchain.toml)
[![edition](https://img.shields.io/badge/edition-2024-1B263B?style=flat-square)](Cargo.toml)
[![license](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-1B998B?style=flat-square)](LICENSE-MIT)
[![no syn](https://img.shields.io/badge/macros-zero%20syn-415A77?style=flat-square)](crates/du-t3-macros)
[![solver](https://img.shields.io/badge/solver-default%20%2B%20--Znext--solver-F4A261?style=flat-square)](.github/workflows/ci.yml)

**[Read the `du-t3` Book → https://levzlotnik.github.io/du-t3/](https://levzlotnik.github.io/du-t3/)**

<br />

<img src="docs/assets/pipeline.svg" alt="du_t3::program! lowers to Rust traits verified by rustc and reflected by cargo-du-t3" width="840" />

</div>

---

## Practical Dependent Types for Stable Rust

`du-t3` embeds an **MLTT + NbE** (Martin-Löf type theory with normalization-by-evaluation) dependent-type layer directly inside Rust where **`rustc`'s own trait solver is the sole soundness kernel**. The `du_t3::program!` proc-macro lowers surface constructs (`zenum`, `zstruct`, `decl zfn`, `zfn`, kind-tagged `impl zenum|zstruct Dom { ... }` blocks, `impl zfn Sig { ... } for Target;` Pi attachments, `:=` / `Eval<L> = R` equalities, and regular Rust `fn`/`impl` items) into the uniform `{Term, Expr, Value}` `{formation, intro, elim, conv}` trait ABI — zero custom type checker, 100% stable library crates, and zero runtime overhead.

- **Built for real Rust engineering, not theorem proving**: Formal theorem proving (`Eq`, `Not`, `Decidable`) is an explicit non-goal (parked in [`IDEAS.md`](IDEAS.md)). `du-t3` focuses on compile-time computation, indexed data structures (`TVec`, `TFin`), protocol typestates, checked bytecode/tensors/schemas, borrowed `'a` records, and dyn-compatible runtime dispatch (`AsDynTrait`).
- **One facade dependency (`du-t3`)**: Add `du-t3`, write `du_t3::setup!();`, and drop `du_t3::program! { ... }` directly alongside ordinary Rust code — no crate-level `#![allow(...)]` required, and `use du_t3::std::*;` never shadows Rust's prelude `Vec`, `Option`, or `Result`.
- **First-class interactive DX (`cargo-du-t3`)**: A single `rustc_private` companion binary preempts raw trait-solver noise with crisp `[dtt]` diagnostics, recursor-first termination checking, closed-world sealing, named `?name` typed holes, batch speculative `fill-holes`, full-block `eval`, an LSP server, and a 13-tool MCP server for AI coding agents.

---

## A Quick Taste

```rust
du_t3::setup!();
use du_t3::std::{TList, TNat};

du_t3::program! {
    use zfn TNat::Mul;

    /// Multiply all dimensions of a type-level tensor shape `S: TList<TNat>`.
    zfn Numel<S: TList::Value<TNat::AsType>>: TNat::Value {
        use TList::intro::*;
        match S {
            Nil<TNat::AsType> => TNat::lit!(1),
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                TNat::Mul<Head, Numel<Tail>>,
        }
    }

    /// Zero-copy reshape: only compiles when `Numel<S>` equals `Numel<S2>` definitionally.
    pub fn reshape<S, S2>(buf: Vec<f32>) -> Vec<f32>
    where
        S: TList::Value<TNat::AsType>,
        S2: TList::Value<TNat::AsType>,
        Numel<S>: TNat::Value,
        Numel<S2>: TNat::Value,
        Numel<S> := Numel<S2>,
    {
        buf
    }
}
```

At compile time, `reshape::<S2x3, S3x2>(v)` — with `S2x3 = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)]` and `S3x2 = TList::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(2)]` — compiles to a no-op move, while reshaping `2 × 3` into `2 × 4` is rejected by `rustc` (`E0271`) and surfaced cleanly by `cargo du-t3 check`.

---

## Explore More Features

<details>
<summary><strong>1. Indexed GADTs (<code>TVec</code> / <code>TFin</code>) &amp; Large Elimination</strong></summary>

Inductive families carry varying indices via Associated Type Bounds (`: <Indices...> -> Type`), and functions can compute `Type`s directly:

```rust
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Length-indexed vectors: `VNil` fixes `N = Zero`, `VCons` fixes `N = Succ<K>`.
    zenum Vec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => Vec::Value<T, N = TNat::Zero>,
        VCons<T, K: TNat::Value, Head: OfType<T>, Tail: Vec::Value<T, N = K>>
            => Vec::Value<T, N = TNat::Succ<K>>,
    }

    /// Safe `Head` — calling on `VNil` is a compile-time error; the `VNil` arm is `!`.
    zfn Head<T: Type, K: TNat::Value, V: Vec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        match V as Vec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            Vec::VNil<T> => !,
            Vec::VCons<T, M: TNat::Value, H: OfType<T>, Tail: Vec::Value<T, N = M>> => H,
        }
    }

    /// Large elimination: compute a type from a boolean.
    zfn PickType<B: TBool::Value, T: Type, F: Type>: Type {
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

`zfn` definitions are completely decoupled from higher-order signatures. Any standalone `zfn` (even from an upstream crate, or partially applied) can be attached to any compatible `decl zfn` signature after the fact with `impl zfn Sig { ... } for Target;`:

```rust
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat};

du_t3::program! {
    use decl zfn TFn;
    use zfn TNat::Add;

    /// Standalone function — knows nothing about `TFn` or `NatOp`.
    zfn Double<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }

    /// First-class unary endofunction signature on `TNat`.
    decl zfn NatOp {} <N: TNat::Value> -> TNat::Value;

    /// Attach `Double` to `NatOp` and to the standard library's `TFn`.
    impl zfn NatOp {} for Double<N>;
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;

    /// Local partial application: fix the first argument of `TNat::Add` to `1`.
    zfn AddOne<N: TNat::Value>: TNat::Value {
        Add<TNat::lit!(1), N>
    }
    impl zfn NatOp {} for AddOne<N>;
}

/// Apply `Double` across a type-level list using `TList::Map`:
type Doubled = TList::Map<
    TNat::AsType,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
    TNat::AsType,
    TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>,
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

    zenum State: <P: Phase::Value, Credits: TNat::Value> -> Type {
        Init => State::Value<P = Phase::Handshake, Credits = TNat::Zero>,
        Ready<C: TNat::Value> => State::Value<P = Phase::Open, Credits = C>,
        Done => State::Value<P = Phase::Closed, Credits = TNat::Zero>,
    }

    /// Borrowed stateful transport record — automatically emits
    /// `Transport::Data<'a, S, I>` and object-safe `Transport::AsDynTrait<'a, S>`.
    zstruct Transport<'a, S: State::Value> {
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
    use zfn TNat::Add;

    zfn Step<A: TNat::Value, B: TNat::Value>: TNat::Value {
        match A {
            TNat::Zero => ?base,
            TNat::Succ<P: TNat::Value> => TNat::Add<?lhs, B>,
        }
    }
}
```

```bash
# Inspect holes, then deep-dive one with inferred obligations, local context, and solver-verified suggestions
cargo du-t3 list-holes --json
cargo du-t3 inspect-hole Step::lhs --json

# Progressively refine or batch-fill holes (dry-run by default; --apply writes only if every fill typechecks)
cargo du-t3 fill-holes --fill Step::lhs="TNat::Succ<?rest>" --json
cargo du-t3 fill-holes --fill Step::lhs=P --apply
```

</details>

---

## Real-World Showcases (`examples/`)

Every showcase crate depends solely on `du-t3`, compiles warning-free with zero `#![allow(...)]`, and includes runtime tests, `compile_fail` doctests, and full `cargo-du-t3` verification:

| Showcase | What It Proves at Compile Time | Key Constructs |
|---|---|---|
| [`examples/tensor`](examples/tensor/src/lib.rs) | Pointer-sized strided tensors (`matmul`, `transpose`, spans) with zero runtime bounds checks | `Size`/`DimIdx`/`Coord` indexed GADTs, `Size::Le<Cosize, BufLen>: IsDefEq<TBool::True>` kernels, `BufferStorage::AsDynTrait` |
| [`examples/protocol`](examples/protocol/src/lib.rs) | Phase- and credit-indexed borrowed `Conn<'a, S>` preventing sends without credits or after close | Two-index GADT `State`, `'a` lifetimes, `Transport::AsDynTrait<'a, S>` |
| [`examples/bytecode`](examples/bytecode/src/lib.rs) | Stack-depth-verified bytecode `Executable<Code>` preventing stack underflow and unbalanced runs | Dependent `Instr: <In: TNat::Value, Out: TNat::Value> -> Type`, `OpCount`, `IsBalanced` |
| [`examples/registry`](examples/registry/src/lib.rs) | Schema-indexed `TableRegistry<S>` with `TFin`-checked column access and `RowWidth` computation | `TVec<ColSpec::AsType, N>`, `TFin`, stateful `ColSpec`/`ColumnView` with `&dyn ColumnView::AsDynTrait` heterogeneous views |

---

## Quickstart

### 1. Add `du-t3` to `Cargo.toml`[^require-driver]

```toml
[dependencies]
du-t3 = "0.1"
```

### 2. Install & verify `cargo-du-t3` (Linux / macOS)

The `du-t3` library crates are 100% stable Rust (`>= 1.99.1`) — your project can stay on any stable Rust toolchain with no `rust-toolchain.toml`. The optional `cargo-du-t3` companion binary (proactive verification, typed holes, LSP, MCP) is installed once against `rustc 1.99.1` and invokes its own built sysroot automatically:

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
cargo du-t3 list-holes --json              # paginate named ?name typed holes
cargo du-t3 inspect-hole Fn::hole --json   # deep-dive one hole + matchable bindings
cargo du-t3 fill-holes --fill Fn::hole="<expr>" --apply
cargo du-t3 eval "{ let A: TNat::Value = TNat::lit!(2); TNat::Add<A, A> }"
cargo du-t3 check-eq "TNat::Add<TNat::lit!(2), TNat::lit!(3)>" "TNat::lit!(5)"
cargo du-t3 show-definition MyZfn
cargo du-t3 lsp                            # stdio Language Server (hover, inlay hints, hole quick-fixes)
cargo du-t3 mcp --project-dir .            # stdio 13-tool MCP server for AI agents
```

---

## Documentation Map

Read the searchable online book at **[https://levzlotnik.github.io/du-t3/](https://levzlotnik.github.io/du-t3/)**, or browse the Markdown sources directly in [`docs/`](docs/README.md) (buildable locally with `mdbook build`):

| Section | Audience | Topics Covered |
|---|---|---|
| **[Part I — Getting Started](https://levzlotnik.github.io/du-t3/01-getting-started/installation.html)** | New users | Installation, `cargo-du-t3` setup, first `du_t3::program!`, userspace mental model (`AsType` vs `Value`, direct `Fn<...>` calls, `OfType<T>`) |
| **[Part II — The `du_t3::program!` Language](https://levzlotnik.github.io/du-t3/02-language/zenum.html)** | Application & library authors | `zenum` (GADTs & stateful constructors), [recursion patterns & guaranteed termination](https://levzlotnik.github.io/du-t3/02-language/recursion-and-termination.html), `zstruct` (GATs, defaults, inline literals), `zfn` & compute blocks, `decl zfn` Pi signatures & attachments, runtime `'a` / `AsDynTrait`, [`du_t3::std`](https://levzlotnik.github.io/du-t3/02-language/std-and-macros.html) (4096-bit Karatsuba tower, `TStr`, radix domains) & domain macros |
| **[Part III — Practical Patterns & Showcases](https://levzlotnik.github.io/du-t3/03-patterns-and-examples/patterns.html)** | Rust engineers | Six reusable DTT design patterns + full multi-file walkthroughs of `examples/tensor` and `examples/registry` |
| **[Part IV — Tooling & Interactive Workflows](https://levzlotnik.github.io/du-t3/04-tooling/cli.html)** | Humans & AI agents | `cargo-du-t3` CLI wrapper & queries, `?name` typed-hole refinement (`list-holes` / `inspect-hole` / `fill-holes`), LSP server, 13-tool MCP server, troubleshooting |
| **[Part V — Internals & Architecture](https://levzlotnik.github.io/du-t3/05-internals/foundations.html)** | Type theorists & contributors | Five consolidated reference chapters: Kernel & Foundations, Zero-`syn` Macro Compiler, `du-t3-driver` DX Stack, Lean/Agda Rosetta Stone & Error Maps (76 UI fixtures), and System Architecture & Testing |

---

## License

Dual-licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT), at your option.

[^require-driver]: Optionally enable `features = ["require-driver"]` on `du-t3` so plain `cargo check` fails with a one-line reminder pointing contributors to `cargo du-t3 check`.