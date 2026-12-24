# `du-t3-driver`

Proactive `rustc_driver` verification pass, deep-embedded `'tcx` named typed-hole engine, and in-process `WorkspaceService` for [`du-t3`](https://crates.io/crates/du-t3).

- **Default build (no `driver` feature):** 100% stable Rust wire/diagnostic types (`DttDiagnostic`, `DiagKind`, `HoleInfoView`, etc.).
- **`--features driver` (Linux / macOS, `rustc 1.99.1` with `rustc-dev` + `rust-src` and `RUSTC_BOOTSTRAP=1`):** enables the full `rustc_private` compiler callbacks, Phase 1 trait-system reflection, Phase 2A/2B checks (exhaustiveness, Size-Change Termination, closed-world, `IsDefEq`, `ValueParamDefEq`, named typed holes), and `WorkspaceService`.

For end-user installation of the CLI, LSP, and MCP server, install [`cargo-du-t3`](https://crates.io/crates/cargo-du-t3).

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
