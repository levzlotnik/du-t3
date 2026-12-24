# `du-t3-macros`

Zero-`syn` proc-macro compiler (`program!`) for [`du-t3`](https://crates.io/crates/du-t3) (**Dependent Uniform Type Theory in Traits**).

Lowers `du_t3::program!` surface syntax (`zenum`, `zstruct`, `decl zfn`, `zfn`, `impl zenum|zstruct Dom`, `impl zfn Sig { ... } for Target;`, `:=` / `Eval<L> = R`, compute blocks, named `?name` typed holes, and regular Rust `fn`/`impl` rewriting) into the uniform `Dom::{Term, Expr, Value}` trait ABI verified directly by `rustc`. Uses `proc-macro2` and `quote` only.

Users should depend on the [`du-t3`](https://crates.io/crates/du-t3) facade crate, which re-exports `program!` as `du_t3::program!`.

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
