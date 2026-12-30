# Installation & Project Setup

`du-t3` comes in two parts so your library crates stay 100% stable Rust while still giving you interactive compiler tooling during development:

1. **The `du-t3` library crate**: 100% stable Rust (`#![no_std]`-compatible), and the **only** dependency your `Cargo.toml` ever needs.
2. **The `cargo-du-t3` companion binary** (optional, Linux & macOS): wraps `cargo` to give you readable `[dtt]` diagnostics, termination checking, interactive `?name` typed holes, CLI queries (`eval`, `check-eq`, `list-holes`, `inspect-hole`, `fill-holes`), an editor LSP server, and an optional MCP server.

---

## 1. Adding `du-t3` to `Cargo.toml`

### Standard Setup (Recommended)

Most crates depend on `du-t3` with its default `std` feature enabled:

```toml
[package]
name = "my-typed-crate"
version = "0.1.0"
edition = "2024"

[dependencies]
du-t3 = "0.1"
```

### Minimal Kernel-Only (`#![no_std]` / No Standard Library Domains)

If you only want the core traits (`Expr`, `HasEval`, `Eval<X>`, `IsDefEq`, `Type`, `InferType`, `Normalizes`, `OfType`), `Unit`, `Void`, `Dtt`, and `du_t3::program!` without the standard domains in `du_t3::std`, disable default features:

```toml
[dependencies]
du-t3 = { version = "0.1", default-features = false }
```

### Enforcing `cargo-du-t3` Across a Team (`require-driver`)

Plain stable `cargo check` still checks types, exhaustiveness, determinism, sealing, and definitional equality, but it skips termination checking and pretty `[dtt]` diagnostics. If you want plain `cargo check` to fail with a pointer to `cargo du-t3 check`, enable `require-driver`:

```toml
[dependencies]
du-t3 = { version = "0.1", features = ["require-driver"] }
```

With `require-driver` enabled, running plain `cargo check` triggers a `compile_error!` from `du_t3::setup!();` telling you to run `cargo du-t3 check` instead. `cargo du-t3 check`, `test`, and `doc` pass `--cfg du_t3_driver` automatically (including to `rustdoc` for doctests).

### Feature Flag Summary

| Feature | Default? | Effect |
|---|---|---|
| `std` | **Yes** | Re-exports the `#![no_std]` `du_t3::std` library (`TBool`, `TOrdering`, `TNat`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`, `TFn2`, `TNibble`, `TUint8..TUint4096`, `TByte`, `TStr`, `t_radix`). `du-t3` stays `#![no_std]` even with `std` enabled. |
| `require-driver` | No | Rejects builds that bypass `cargo-du-t3` via `#[cfg(not(du_t3_driver))] compile_error!(...)`. |

---

## 2. Installing `cargo-du-t3`

Because `cargo-du-t3` links against `rustc`'s internal APIs to inspect your crate directly (see [Driver & Interactive Tooling](../05-internals/driver.md) for the internals), it builds against the pinned Rust `1.99.1` toolchain with its `rustc-dev` and `rust-src` components:

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3
```

### Platform-Specific Notes

- **macOS (Apple Silicon & Intel)**: Works out of the box once Xcode Command Line Tools are installed.
- **Linux with a non-system `cc` on `PATH`** (Nix, Conda, Linuxbrew, custom toolchains): If `cargo install` or `cargo du-t3` hits a `GLIBC_2.xx` mismatch against rustup's `librustc_driver.so`, pass the system linker explicitly:
  ```bash
  RUSTC_BOOTSTRAP=1 \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc \
    cargo +1.99.1 install cargo-du-t3
  ```
- **Windows**: The `du-t3` library crates compile natively on Windows; `cargo-du-t3` currently targets Linux, macOS, and WSL2.

### Verify Your Installation (`cargo du-t3 doctor`)

Run `doctor` to check that the binary, toolchain, and required components are in place:

```bash
$ cargo du-t3 doctor
cargo-du-t3 0.1.2
  built rustc:   rustc 1.99.1 (58cf8f9c3 2026-10-13)
  active rustc:  rustc 1.99.1 (58cf8f9c3 2026-10-13) (matches)
  sysroot:       /home/you/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu
  rustc-dev:     ok
  rust-src:      ok
```

If your project uses a different stable toolchain (say `1.100+` or `nightly`), `doctor` prints `(decoupled — uses built sysroot)` and still succeeds. `cargo du-t3` automatically invokes its own `1.99.1` sysroot and builds into `target/du-t3` so your normal `cargo build` cache stays untouched. Pass `--json` for machine-readable output.

---

## 3. Bootstrapping a Project with `cargo du-t3 init`

`cargo du-t3 init` sets up either a brand-new crate or an existing repository without clobbering existing files:

```bash
# Fresh library crate
cargo new --lib shaped-ops && cd shaped-ops
cargo du-t3 init

# Optional: also generate MCP config and syntax reference for AI tools
cargo du-t3 init --with-mcp --with-skill
```

### Exact Files Managed by `init`

| File | Behavior |
|---|---|
| `Cargo.toml` | Creates a starter manifest in an empty directory, or adds `du-t3` under `[dependencies]` if missing. Does **not** create `rust-toolchain.toml` or edit `.cargo/config.toml`. |
| `src/lib.rs` | Created with a minimal `du_t3::setup!();` starter **only if `src/lib.rs` does not already exist**. |
| `.mcp.json` | Written **only** with `--with-mcp`. |
| `.agents/skills/du-t3/SKILL.md` | Installed **only** with `--with-skill`. |

---

## 4. Opening a File with `du_t3::setup!();`

Every `.rs` file containing a `du_t3::program! { ... }` block starts with `du_t3::setup!();`:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    /// Your first domain lives right alongside normal Rust items.
    zenum TrafficLight {
        Red,
        Yellow,
        Green,
    }

    impl zenum TrafficLight {
        zfn Next<Self>: TrafficLight::Value {
            match Self {
                TrafficLight::Red => TrafficLight::Green,
                TrafficLight::Green => TrafficLight::Yellow,
                TrafficLight::Yellow => TrafficLight::Red,
            }
        }
    }
}

#[test]
fn traffic_light_cycles() {
    assert_defeq::<TrafficLight::Next<TrafficLight::Red>, TrafficLight::Green>();
    assert_defeq::<TrafficLight::Next<TrafficLight::Green>, TrafficLight::Yellow>();
    assert_defeq::<TrafficLight::Next<TrafficLight::Yellow>, TrafficLight::Red>();
}
```

### How `du_t3::program!` Integrates with Rust

- **`du_t3::setup!();` never clashes with `use du_t3;`**: it expands strictly to `use ::du_t3::prelude::*;` and never re-binds the `du_t3` crate name, so it is safe to repeat.
- **`use du_t3::std::*;` never shadows Rust's prelude**: every standard domain uses a `T*` prefix (`TVec`, `TOption`, `TResult`, `TOrdering`, `TNat`, `TBool`, `TFin`, `TList`, `TPair`, `TFn`), leaving `Vec`, `Option`, `Result`, and `Ordering` untouched.
- **No crate-level `#![allow(...)]` needed**: each module generated by `du_t3::program!` adds its own `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]`, so your crate compiles cleanly even under `#![deny(warnings)]`.

---

## 5. Smoke-Testing Your Setup

Run both commands in your crate:

```bash
cargo test         # verifies plain stable rustc compiles and passes your tests
cargo du-t3 test   # verifies all extra checks (exhaustiveness, termination, holes, IsDefEq) pass too
```

Once both are green, continue to **[Your First `du_t3::program!`](quickstart.md)** for a guided walkthrough.
