# Installation & Project Setup

`du-t3` splits cleanly into two pieces so your library crates stay 100% stable Rust while your day-to-day workflow gets full interactive compiler tooling:

1. **The `du-t3` library crate** — 100% stable Rust (`#![no_std]`-compatible kernel and stdlib), the **only** dependency you ever add to your `Cargo.toml`.
2. **The `cargo-du-t3` companion binary** (Linux & macOS) — a single self-dispatching executable that layers proactive `[dtt]` diagnostics, Size-Change Termination (SCT), named `?name` typed holes, CLI queries (`eval`, `check-eq`, `list-holes`, `inspect-hole`, `fill-holes`), LSP, and MCP right on top of `rustc`.

---

## 1. Adding `du-t3` to `Cargo.toml`

### Standard Setup (Recommended)

Most crates simply depend on `du-t3` with its default `std` feature enabled:

```toml
[package]
name = "my-typed-crate"
version = "0.1.0"
edition = "2024"

[dependencies]
du-t3 = "0.1"
```

### Minimal Kernel-Only (`#![no_std]` / No Standard Library Domains)

If you want only the 7 kernel judgement traits (`Expr`, `HasEval` plus the `Eval<X>` projection alias, `IsDefEq`, `Type`, `InferType`, `Normalizes`, `OfType`), `Unit`, `Void`, `Dtt`, and `du_t3::program!` — without `du_t3::std` — disable default features:

```toml
[dependencies]
du-t3 = { version = "0.1", default-features = false }
```

### Enforcing `cargo-du-t3` Across a Team (`require-driver`)

Plain stable `cargo check` enforces type checking, exhaustiveness, determinism, sealing, and definitional equality, but does **not** run Size-Change Termination (SCT) or emit pretty `[dtt]` diffs. If you want plain `cargo check` to fail loudly with a friendly pointer to `cargo du-t3 check`, opt into `require-driver`:

```toml
[dependencies]
du-t3 = { version = "0.1", features = ["require-driver"] }
```

When `require-driver` is enabled and someone runs plain `cargo check` instead of `cargo du-t3 check`, `du_t3::setup!();` expands a `#[cfg(not(du_t3_driver))] compile_error!(...)` explaining the exact command to run. Under `cargo du-t3 check` / `test` / `doc`, `--cfg du_t3_driver` is injected automatically (including into `RUSTDOCFLAGS` for doctests).

### Feature Flag Summary

| Feature | Default? | Effect |
|---|---|---|
| `std` | **Yes** | Re-exports the `#![no_std]` `du_t3::std` library (`TBool`, `TOrdering`, `TNat`, `TFin`, `TOption`, `TResult`, `TPair`, `TList`, `TVec`, `TFn`, `TFn2`, `TNibble`, `TUint8..TUint4096`, `TByte`, `TStr`, `t_radix`). `du-t3` remains `#![no_std]` even with `std` enabled. |
| `require-driver` | No | Rejects builds that bypass `cargo-du-t3` via `#[cfg(not(du_t3_driver))] compile_error!(...)`. |

---

## 2. Installing `cargo-du-t3`

Because `cargo-du-t3` links `rustc_private` to inspect `TyCtxt<'tcx>` directly in-process (zero external parser, zero separate type checker), install the pinned Rust toolchain (`1.99.1`) along with its `rustc-dev` and `rust-src` components, then install `cargo-du-t3`:

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3
```

### Platform-Specific Notes

- **macOS (Apple Silicon & Intel)**: Works out of the box with the two commands above once Xcode Command Line Tools are installed.
- **Linux with a non-system `cc` on `PATH`** (Nix, Conda, Linuxbrew, custom toolchains): If `cargo install` or `cargo du-t3` complains about a `GLIBC_2.xx` mismatch against rustup's `librustc_driver.so`, pass the system linker explicitly:
  ```bash
  RUSTC_BOOTSTRAP=1 \
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc \
    cargo +1.99.1 install cargo-du-t3
  ```
- **Windows**: The `du-t3` library crates compile on Windows without issue; `cargo-du-t3` currently targets Unix (Linux & macOS) or WSL2 on Windows.

### Verify Your Installation (`cargo du-t3 doctor`)

Run `doctor` to confirm the binary, active toolchain, and components match cleanly:

```bash
$ cargo du-t3 doctor
cargo-du-t3 0.1.0
  built rustc:   rustc 1.99.1 (58cf8f9c3 2026-10-13)
  active rustc:  rustc 1.99.1 (58cf8f9c3 2026-10-13) (matches)
  sysroot:       /home/you/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu
  rustc-dev:     ok
  rust-src:      ok
```

When your project uses a different stable toolchain (e.g. `1.100+` or `nightly`), `doctor` prints `(decoupled — uses built sysroot)` and still passes — `cargo du-t3` pins `RUSTC`/`RUSTDOC` to its own built `1.99.1` sysroot automatically (and isolates `target/du-t3` so your normal `cargo build` cache is untouched). Add `--json` for a machine-readable `DoctorReport` (used by editor integrations).

---

## 3. Bootstrapping a Project with `cargo du-t3 init`

Whether you are starting a fresh crate or adopting `du-t3` inside an existing repository, `cargo du-t3 init` sets up the project idempotently:

```bash
# Example A: Fresh library crate
cargo new --lib shaped-ops && cd shaped-ops
cargo du-t3 init

# Example B: Existing crate + AI-agent MCP config & syntax skill handbook
cargo du-t3 init --with-mcp --with-skill
```

### Exact Files Managed by `init`

| File | Behavior |
|---|---|
| `Cargo.toml` | Creates a starter manifest when bootstrapping an empty directory, or adds `du-t3` under `[dependencies]` if not already present. (`init` does **not** create `rust-toolchain.toml` or touch `.cargo/config.toml` — `cargo-du-t3` invokes its own built sysroot automatically.) |
| `src/lib.rs` | Created with a minimal `du_t3::setup!();` starter **only if `src/lib.rs` does not already exist** — existing code is never overwritten. |
| `.mcp.json` | Written **only** when `--with-mcp` is passed. |
| `.agents/skills/du-t3/SKILL.md` | Installed **only** when `--with-skill` is passed. |

---

## 4. Opening a File with `du_t3::setup!();`

Every `.rs` file that contains a `du_t3::program! { ... }` block opens with `du_t3::setup!();`:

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

### Three Ergonomic Guarantees

1. **`du_t3::setup!();` never clashes with `use du_t3;`**: It expands strictly to `use ::du_t3::prelude::*;` (bringing `Expr`, `HasEval`, `Eval`, `IsDefEq`, `assert_defeq`, `Type`, `InferType`, `Normalizes`, `OfType`, `Unit`, `Void`, and `Dtt` into scope) and never re-binds the `du_t3` crate identifier.
2. **`use du_t3::std::*;` never shadows Rust's prelude**: Every standard domain uses a `T*` prefix (`TVec`, `TOption`, `TResult`, `TOrdering`, `TNat`, `TBool`, `TFin`, `TList`, `TPair`, `TFn`), so Rust's `Vec`, `Option`, `Result`, and `Ordering` stay completely untouched.
3. **Zero crate-level `#![allow(...)]` boilerplate**: Every module emitted by `du_t3::program!` stamps its own `#[allow(non_snake_case, non_camel_case_types, type_alias_bounds)]` so your crate compiles warning-free even under `#![deny(warnings)]`.

---

## 5. Smoke-Testing Your Setup

Run both commands in your new crate:

```bash
cargo test         # proves 100% stable rustc compiles and passes your tests
cargo du-t3 test   # proves all proactive DTT checks (exhaustiveness, SCT, holes, IsDefEq) pass too
```

Once both are green, move on to **[Your First `du_t3::program!`](quickstart.md)** for a guided three-part walkthrough!
