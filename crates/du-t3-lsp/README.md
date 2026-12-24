# `du-t3-lsp`

Language Server Protocol (LSP) server for [`du-t3`](https://crates.io/crates/du-t3) backed by [`du-t3-driver`](https://crates.io/crates/du-t3-driver).

Provides `[dtt]` diagnostics, hover, inlay hints, and interactive `?name` typed-hole quick-fix code actions over stdio (`cargo du-t3 lsp`). Enable the `driver` feature against `rustc 1.99.1` (`rustc-dev` + `rust-src`, `RUSTC_BOOTSTRAP=1`).

For end-user installation, install [`cargo-du-t3`](https://crates.io/crates/cargo-du-t3).

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
