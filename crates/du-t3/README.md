# `du-t3`

**Dependent Uniform Type Theory in Traits** — practical MLTT + NbE dependent types directly in stable Rust, where **`rustc`'s own trait solver is the sole kernel**.

- **100% stable `#![no_std]` library crate** (always `#![no_std]`, even with the default `std` feature enabling `du_t3::std::{TBool, TOrdering, TNat, TFin, TOption, TResult, TPair, TList, TVec, TFn, TFn2, TNibble, TUint8..TUint4096, TByte, TStr, t_radix}`).
- **One dependency (`du-t3`)**: open files with `du_t3::setup!();` and write `du_t3::program! { ... }` alongside ordinary Rust code — no crate-level `#![allow(...)]` required.
- **Full Rust interop**: indexed GADTs (`zenum`), dependent records (`zstruct`) with GATs, default `const`s, borrowed `'a` lifetimes, and auto-emitted object-safe `AsDynTrait`.
- **Interactive DX companion (`cargo-du-t3`)**: proactive `[dtt]` diagnostics, Size-Change Termination, named `?name` typed holes, LSP, and a 13-tool MCP server.

## Quickstart

```toml
[dependencies]
du-t3 = "0.1"
```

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

    /// Zero-copy reshape: only compiles when `Numel<S>` equals `Numel<S2>`.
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

## Companion Driver CLI (`cargo-du-t3`, Unix / `rustc 1.99.1`)

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3
cargo du-t3 doctor
cargo du-t3 check
```

## Links

- **Book & Documentation:** <https://levzlotnik.github.io/du-t3/>
- **Repository & Showcases (`tensor`, `protocol`, `bytecode`, `registry`):** <https://github.com/levzlotnik/du-t3>
- **API Docs:** <https://docs.rs/du-t3>

## License

Dual-licensed under either of [Apache License, Version 2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
