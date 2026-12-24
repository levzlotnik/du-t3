# `du-t3-mcp`

13-tool Model Context Protocol (MCP) server for [`du-t3`](https://crates.io/crates/du-t3) backed by [`du-t3-driver`](https://crates.io/crates/du-t3-driver).

Exposes `check`, `list_holes`, `inspect_hole`, `fill_holes`, `list_program`, `list_domain`, `find_by_type`, `show_definition`, `suggest_arms`, `inspect_goal`, `eval`, `check_eq`, and `cargo_verify` over stdio (`cargo du-t3 mcp`). Enable the `driver` feature against `rustc 1.99.1` (`rustc-dev` + `rust-src`, `RUSTC_BOOTSTRAP=1`).

For end-user installation, install [`cargo-du-t3`](https://crates.io/crates/cargo-du-t3).

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
