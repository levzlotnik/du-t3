<div align="center">

<img src="docs/assets/du-t3-mascot.png" alt="du-t3 mascot — a vacationing crustacean clearing compile-time customs with a DU-T³ duty-free bag" width="220" />

# `du-t3`

**Type-level data structures, functions, and indexed types for stable Rust**
*(pronounced "duty-free" — checked at compile time, zero runtime baggage)*

[![crates.io](https://img.shields.io/crates/v/du-t3?style=flat-square&color=E4572E)](https://crates.io/crates/du-t3)
[![book](https://img.shields.io/badge/docs-du--t3%20Book-2A9D8F?style=flat-square)](https://levzlotnik.github.io/du-t3/)
[![docs.rs](https://img.shields.io/docsrs/du-t3?style=flat-square&color=415A77)](https://docs.rs/du-t3)
[![license](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-1B998B?style=flat-square)](LICENSE-MIT)

**[Read the Book](https://levzlotnik.github.io/du-t3/)** · **[API Docs](https://docs.rs/du-t3)** · **[Examples](examples/)**

<br />

<img src="docs/assets/pipeline.svg" alt="du_t3::program! lowers to Rust traits checked by rustc, with optional cargo-du-t3 tooling" width="840" />

</div>

---

`du-t3` lets you write type-level enums, structs, pattern matches, and recursive functions directly inside ordinary Rust code — and have **`rustc` itself check and evaluate them at compile time**.

There is no custom compiler and no separate type checker. `du_t3::program!` is a proc-macro that lowers your definitions into standard Rust traits, so everything compiles on stable Rust (`>= 1.99.1`) and erases away to zero runtime overhead.

### What it's for (and what it isn't)

- **Practical compile-time invariants**: tensor shapes, length-indexed vectors, protocol state machines, checked bytecode stacks, typed table schemas, and zero-overhead runtime structs with lifetimes (`'a`) and `dyn` dispatch.
- **Not a theorem prover or a new language**: formal math proofs (`Eq`, `Not`, `Decidable`) and runtime-logic verification are intentionally out of scope. It's a regular Rust crate for people who have wished `typenum` or `const` generics let them just write an enum and a `match`.
- **Just one crate to depend on**: add `du-t3` to `Cargo.toml`, put `du_t3::setup!();` at the top of a file, and write `du_t3::program! { ... }` next to normal Rust code. Standard type-level types use a `T*` prefix (`TNat`, `TVec`, `TList`, `TOption`, `TResult`) so they never shadow Rust's prelude.
- **Optional tooling (`cargo-du-t3`)**: plain `cargo build` already enforces type checking, exhaustiveness, and equality. When you want friendlier error messages, named typed holes (`?hole`), termination checking, or an editor LSP (Neovim / Helix), install `cargo-du-t3`.

### Status & trade-offs

`du-t3` is an early (`0.1.x`), experimental library — not production-ready infrastructure:

- **Expect rough edges**: surface syntax, kind-tagged imports (`use zfn` / `use ctor`), and stdlib APIs are still evolving.
- **Trait-solver costs apply**: everything compiles down to Rust traits, so deep type-level computation adds compile time, can hit `recursion_limit`, and produces verbose raw `rustc` errors without `cargo-du-t3`.
- **Narrow scope by design**: `du-t3` only checks the type-level properties you model inside `du_t3::program!`; it doesn't verify arbitrary Rust function bodies or replace tools like Lean, Verus, or Kani.
- **`cargo-du-t3` is Unix-only and version-pinned**: the library crate is 100% stable Rust (`>= 1.99.1`), while the optional CLI/LSP binary links `rustc_private` on `1.99.1` (Linux / macOS / WSL2).

Issues, ergonomics feedback, and small PRs are very welcome.

---

## Quick Example

Define a type-level function `Numel` that multiplies a list of dimensions, then gate `reshape` on compile-time element-count equality (`:=`):

```rust
du_t3::setup!();
use du_t3::std::{TList, TNat};

du_t3::program! {
    use zfn TNat::Mul;

    /// Multiply all dimensions of a type-level tensor shape.
    zfn Numel<S: TList::Value<TNat::AsType>>: TNat::Value {
        use TList::intro::*;
        match S {
            Nil<TNat::AsType> => TNat::lit!(1),
            Cons<TNat::AsType, Head: TNat::Value, Tail: TList::Value<TNat::AsType>> =>
                TNat::Mul<Head, Numel<Tail>>,
        }
    }

    /// Zero-copy reshape: compiles only when `Numel<S>` equals `Numel<S2>`.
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

Reshaping `2 × 3` into `3 × 2` compiles to a no-op move. Reshaping `2 × 3` into `2 × 4` is a compile-time error in `rustc`.

---

## More Examples

<details>
<summary><strong>1. Indexed enums (GADTs) &amp; computing types</strong></summary>

Enums can carry indices that vary per variant (like a vector's length), so impossible branches are marked `!` instead of panicking at runtime. Functions can also return `Type` directly:

```rust
du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Length-indexed vector: `VNil` has length `Zero`, `VCons` has length `Succ<K>`.
    zenum Vec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => Vec::Value<T, N = TNat::Zero>,
        VCons<T, K: TNat::Value, Head: OfType<T>, Tail: Vec::Value<T, N = K>>
            => Vec::Value<T, N = TNat::Succ<K>>,
    }

    /// Total `Head` — calling on `VNil` fails to compile; the `VNil` arm is `!`.
    zfn Head<T: Type, K: TNat::Value, V: Vec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        match V as Vec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            Vec::VNil<T> => !,
            Vec::VCons<T, M: TNat::Value, H: OfType<T>, Tail: Vec::Value<T, N = M>> => H,
        }
    }

    /// Compute a type from a type-level boolean.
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
<summary><strong>2. Higher-order functions (<code>decl zfn</code>)</strong></summary>

You can declare a function signature with `decl zfn` and attach any matching `zfn` to it after the fact with `impl zfn`:

```rust
du_t3::setup!();
use du_t3::std::{TFn, TList, TNat};

du_t3::program! {
    use decl zfn TFn;
    use zfn TNat::Add;

    /// Ordinary type-level function — doesn't need to know about `TFn` or `NatOp`.
    zfn Double<N: TNat::Value>: TNat::Value {
        Add<N, N>
    }

    /// Function signature taking a `TNat` and returning a `TNat`.
    decl zfn NatOp {} <N: TNat::Value> -> TNat::Value;

    /// Attach `Double` to `NatOp` and to the standard library's `TFn`.
    impl zfn NatOp {} for Double<N>;
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;

    /// Partial application: fix the first argument of `TNat::Add` to `1`.
    zfn AddOne<N: TNat::Value>: TNat::Value {
        Add<TNat::lit!(1), N>
    }
    impl zfn NatOp {} for AddOne<N>;
}

/// Map `Double` over `[1, 2, 3]` at compile time:
type Doubled = TList::Map<
    TNat::AsType,
    TList::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)],
    TNat::AsType,
    TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>,
>;
```

</details>

<details>
<summary><strong>3. Runtime records, lifetimes (<code>'a</code>) &amp; <code>dyn</code> dispatch</strong></summary>

`zstruct` pairs type-level indices with normal stateful Rust methods, borrowed lifetimes, and an automatically generated object-safe `AsDynTrait`:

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

    /// Generates `Transport::Data<'a, S, I>` and object-safe `Transport::AsDynTrait<'a, S>`.
    zstruct Transport<'a, S: State::Value> {
        fn peer(&self) -> &'a str;
        fn send_bytes(&mut self, frame: &str);
    }
}
```

</details>

<details>
<summary><strong>4. Named typed holes (<code>?name</code>)</strong></summary>

Leave named holes (`?base`, `?lhs`, ...) while writing a `zfn`, then inspect their expected types, local bindings, and candidate fills in your editor (via LSP hover & quick-fixes) or from the CLI:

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
cargo du-t3 list-holes
cargo du-t3 inspect-hole Step::lhs
cargo du-t3 fill-holes --fill Step::lhs=P --apply
```

</details>

---

## Standard Library (`du_t3::std`)

`du-t3` ships with a `#![no_std]` standard library enabled by default (disable it with `default-features = false` if you only want the macro and core traits). Every domain uses a `T*` prefix, so `use du_t3::std::*;` never shadows Rust's `Vec`, `Option`, `Result`, or `Ordering`.

| Category | Types & Highlights |
|---|---|
| **Primitives & bounds** | `TBool` (`If`, `IfType`, `And`/`Or`/`Not`), `TOrdering`, `TNat` (`lit!`, `Add`, `Mul`, `Sub`, `Cmp`, `Min`/`Max`), `TFin` (`lit!(i below n)`, `Weaken`) |
| **Containers** | `TOption`, `TResult`, `TPair`, `TList` (`lit!`, `Append`, `Reverse`, `Map`, `Foldl`/`Foldr`), length-indexed `TVec` (`Head`, `Tail`, `Index`, `Zip`, `Map`, `Foldl`/`Foldr`) |
| **Higher-order signatures** | `TFn` (unary) and `TFn2` (binary) for passing `zfn`s into `Map` / `Foldl` / `Foldr` |
| **Large integers** | Fixed-width `TNibble`, `TUint8`..`TUint4096` (including `TUint2048::Mul -> TUint4096` with `t_uint::lit!`, `reify`, `to_hex`) and arbitrary-precision radix integers (`TBin`, `TNNBin`, `TOct`, `TDec`, `THex`) |
| **Strings** | `TByte` and compile-time UTF-8 `TStr` (`TStr::lit!("...")`, `Len`, `Concat`, `Eq`, `StartsWith`, `to_str`) |

Most numeric, boolean, and string domains also provide runtime `Reify` / `to_*` helpers so compile-time results convert cleanly back into normal Rust values:

```rust
du_t3::setup!();
use du_t3::std::{TFin, TNat, TStr, TUint64, TVec, reify, t_uint, to_hex};

type Greeting = TStr::Concat<TStr::lit!("hello, "), TStr::lit!("du-t3!")>;
assert_eq!(TStr::to_str::<Greeting>(), "hello, du-t3!");

type Vec2 = TVec::lit![TNat::AsType; TNat::lit!(9), TNat::lit!(8)];
assert_defeq::<TVec::Index<TNat::AsType, Vec2, TFin::lit!(1 below 2)>, TNat::lit!(8)>();

type Prod = TUint64::Mul<
    t_uint::lit!(0x0000_0001_0000_0002 as u64),
    t_uint::lit!(0x0000_0003_0000_0004 as u64),
>;
assert_eq!(reify::<u128, Prod>(), 0x0000_0001_0000_0002u128 * 0x0000_0003_0000_0004u128);
assert_eq!(to_hex::<Prod>(), "00000000000000030000000a00000008");
```

See the [Standard Library guide](https://levzlotnik.github.io/du-t3/02-language/std-and-macros.html) for the full API.

---

## Examples (`examples/`)

Every example crate depends only on `du-t3`, compiles with normal `cargo test`, and includes runtime tests plus `compile_fail` doctests:

| Example | What it checks at compile time |
|---|---|
| [`examples/tensor`](examples/tensor/src/lib.rs) | Pointer-sized strided tensors (`matmul`, `transpose`, spans) with compile-time bounds verification |
| [`examples/protocol`](examples/protocol/src/lib.rs) | Phase- and credit-indexed borrowed `Conn<'a, S>` preventing sends without credits or after close |
| [`examples/bytecode`](examples/bytecode/src/lib.rs) | Stack-depth-verified bytecode preventing stack underflow and unbalanced programs |
| [`examples/registry`](examples/registry/src/lib.rs) | Schema-indexed columnar table with compile-time column bounds, row width calculation, and `&dyn` column views |

---

## Getting Started

Add `du-t3` to `Cargo.toml`:

```toml
[dependencies]
du-t3 = "0.1"
```

That's all you need for plain stable Rust (`cargo build` / `cargo test`).[^require-driver]

### Optional companion CLI & LSP (`cargo-du-t3`, Linux / macOS)

If you want cleaner diagnostics, termination checking, typed-hole inspection, or editor LSP support (Neovim / Helix), install `cargo-du-t3` once against `rustc 1.99.1` (your own project can stay on any stable Rust `>= 1.99.1`):

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3
cargo du-t3 doctor
```

Common commands:

```bash
cargo du-t3 check                               # rustc + clearer [dtt] diagnostics & termination checks
cargo du-t3 test                                # run tests under the driver
cargo du-t3 list-holes                          # list named ?name holes
cargo du-t3 inspect-hole Fn::hole               # show expected type, in-scope bindings, and suggestions
cargo du-t3 fill-holes --fill Fn::hole=X --apply
cargo du-t3 eval "TNat::Add<TNat::lit!(2), TNat::lit!(3)>"
cargo du-t3 lsp                                 # Language Server (hover, inlay hints, hole & match quick-fixes)
```

*(There is also an optional MCP server — `cargo du-t3 mcp` / `cargo du-t3 init --with-mcp` — documented in the tooling chapter.)*

---

## Documentation

Read the book online at **[https://levzlotnik.github.io/du-t3/](https://levzlotnik.github.io/du-t3/)**, or browse [`docs/`](docs/README.md) directly:

- **[Getting Started](https://levzlotnik.github.io/du-t3/01-getting-started/installation.html)** — installation, first `du_t3::program!`, and the core mental model (`AsType` vs `Value`, `OfType<T>`, calling `zfn`s).
- **[Language Guide](https://levzlotnik.github.io/du-t3/02-language/zenum.html)** — `zenum` (including indexed enums & runtime fields), recursion & termination, `zstruct`, `zfn` & `let` blocks, `decl zfn`, runtime interop, and `du_t3::std`.
- **[Patterns & Examples](https://levzlotnik.github.io/du-t3/03-patterns-and-examples/patterns.html)** — practical idioms and walkthroughs of `examples/tensor` and `examples/registry`.
- **[Tooling](https://levzlotnik.github.io/du-t3/04-tooling/cli.html)** — `cargo-du-t3` CLI, typed-hole workflow, Neovim/Helix LSP setup (see [`editors/nvim/lsp/du_t3.lua`](editors/nvim/lsp/du_t3.lua)), MCP, and troubleshooting.
- **[Internals](https://levzlotnik.github.io/du-t3/05-internals/foundations.html)** — for curious contributors and type-theory folks: how `du-t3` lowers to Rust traits (MLTT + NbE), the macro compiler, the `rustc_private` driver, and the Lean/Agda comparison.

---

## License

Dual-licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT), at your option.

[^require-driver]: Optionally enable `features = ["require-driver"]` on `du-t3` if you want plain `cargo check` to remind contributors to run `cargo du-t3 check`.
