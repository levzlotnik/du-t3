# `cargo-du-t3`

Optional companion CLI, Cargo wrapper, typed-hole query tool, LSP server, and MCP server for [`du-t3`](https://crates.io/crates/du-t3).

## Installation (Linux / macOS, `rustc 1.99.1`)

The `du-t3` library crates are 100% stable Rust (`>= 1.99.1`). `cargo-du-t3` links against `rustc_private` on `1.99.1` and uses its own sysroot automatically, so your project doesn't need a `rust-toolchain.toml`:

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3
cargo du-t3 doctor
```

On Linux systems where `cc` on `PATH` uses a different glibc than rustup's `librustc_driver.so`, pass `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc`.

## Common Commands

```bash
cargo du-t3 init
cargo du-t3 check / test / build / clippy / doc / run
cargo du-t3 list-holes
cargo du-t3 inspect-hole Fn::hole
cargo du-t3 fill-holes --fill Fn::hole="<expr>" --apply
cargo du-t3 eval "TNat::Add<TNat::lit!(2), TNat::lit!(3)>"
cargo du-t3 check-eq "TNat::Add<TNat::lit!(2), TNat::lit!(3)>" "TNat::lit!(5)"
cargo du-t3 lsp
cargo du-t3 mcp --project-dir .
```

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
