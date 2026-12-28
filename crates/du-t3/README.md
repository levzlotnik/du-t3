# `du-t3`

Type-level data structures, functions, and indexed types for stable Rust, checked and evaluated by **`rustc`'s own trait solver** with zero runtime overhead.

- **100% stable `#![no_std]` library crate** (always `#![no_std]`, even with the default `std` feature enabling `du_t3::std`: `TBool`, `TOrdering`, `TNat`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`, `TFn2`, `TNibble`, `TUint8..TUint4096`, `TByte`, `TStr`, and `t_radix`).
- **One dependency (`du-t3`)**: put `du_t3::setup!();` at the top of a file and write `du_t3::program! { ... }` next to ordinary Rust code (no crate-level `#![allow(...)]` needed).
- **Built for real Rust code, not theorem proving**: indexed enums (`zenum`), dependent structs (`zstruct`) with lifetimes (`'a`) and auto-generated `AsDynTrait`, compile-time functions (`zfn`), and higher-order signatures (`decl zfn`).
- **Optional tooling (`cargo-du-t3`)**: cleaner diagnostics, termination checking, named `?name` typed holes, editor LSP (Neovim / Helix), and optional MCP support.

> **Status:** Early and experimental (`0.1.x`). Expect rough edges around macro syntax and compile-time trait-solver overhead; `du-t3` checks only the type-level invariants you write in `du_t3::program!` and is not a formal verification tool or a replacement for Lean/Verus.

## Quickstart

```toml
[dependencies]
du-t3 = "0.1"
```

```rust
du_t3::setup!();
use du_t3::std::{TList, TNat};

du_t3::program! {
    // Tell `program!` that the qualified path `TNat::Mul` is a type-level function.
    extern TNat::Mul is zfn;

    /// Multiply all dimensions of a type-level tensor shape.
    /// `TNat::AsType` names the element type; `::Value` constrains a normalized value.
    zfn Numel<S: TList::Value<TNat::AsType>>: TNat::Value {
        // Import just the list constructors (`Nil`, `Cons`), not `TList::Value`/`AsType`.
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
        // Bounding `Numel<S>` and `Numel<S2>` triggers compile-time evaluation.
        Numel<S>: TNat::Value,
        Numel<S2>: TNat::Value,
        Numel<S> := Numel<S2>,
    {
        buf
    }
}

fn main() {
    type S2x3 = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(3)];
    type S3x2 = TList::lit![TNat::AsType; TNat::lit!(3), TNat::lit!(2)];
    type S2x4 = TList::lit![TNat::AsType; TNat::lit!(2), TNat::lit!(4)];

    let buf = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let reshaped = reshape::<S2x3, S3x2>(buf); // compiles: 2 * 3 == 3 * 2 == 6
    assert_eq!(TNat::to_usize::<Numel<S3x2>>(), 6);

    // let bad = reshape::<S2x3, S2x4>(reshaped); // compile error: 6 != 8
}
```

## Optional Companion CLI & LSP (`cargo-du-t3`, Linux / macOS)

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3
cargo du-t3 doctor
cargo du-t3 check
```

## Links

- **Book & Guide:** <https://levzlotnik.github.io/du-t3/>
- **Repository & Examples (`tensor`, `protocol`, `bytecode`, `registry`):** <https://github.com/levzlotnik/du-t3>
- **API Docs:** <https://docs.rs/du-t3>

## License

Dual-licensed under either of [Apache License, Version 2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT License](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
