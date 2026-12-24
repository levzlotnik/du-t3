# `cargo-du-t3`

Unified CLI, `RUSTC_WORKSPACE_WRAPPER`, interactive query runner, LSP server, and 13-tool MCP server for [`du-t3`](https://crates.io/crates/du-t3).

## Installation (Linux / macOS, `rustc 1.99.1`)

The `du-t3` library crates are 100% stable Rust. `cargo-du-t3` links against `rustc_private` on the pinned `1.99.1` toolchain:

```bash
rustup toolchain install 1.99.1 --component rustc-dev --component rust-src
RUSTC_BOOTSTRAP=1 cargo +1.99.1 install cargo-du-t3 --features driver
cargo du-t3 doctor
```

On Linux systems where `cc` on `PATH` uses a different glibc than rustup's `librustc_driver.so`, pass `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/usr/bin/cc`.

## Subcommands

```bash
cargo du-t3 init [--with-mcp] [--with-skill]
cargo du-t3 check / test / build / clippy / doc / run
cargo du-t3 list-holes --json
cargo du-t3 inspect-hole Fn::hole --json
cargo du-t3 fill-holes --fill Fn::hole="<expr>" --apply
cargo du-t3 eval "{ let A: TNat::Value = TNat::lit!(2); TNat::Add<A, A> }"
cargo du-t3 check-eq "TNat::Add<TNat::lit!(2), TNat::lit!(3)>" "TNat::lit!(5)"
cargo du-t3 lsp
cargo du-t3 mcp --project-dir .
```

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
