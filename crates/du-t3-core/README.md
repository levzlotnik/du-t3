# `du-t3-core`

Minimal `#![no_std]`, zero-dependency hand-written kernel for [`du-t3`](https://crates.io/crates/du-t3) (**Dependent Uniform Type Theory in Traits**).

Defines the seven foundational judgement traits (`Expr`, `HasEval` + `Eval<X>`, `IsDefEq`, `Type`, `InferType`, `Normalizes`, `OfType`), the uniform `Unit` and `Void` domains, and the self-hosted `Dtt` meta-domain (`Dtt::ExprKind`, `Dtt::Evaluator`, and global `Dtt::*` markers).

Users should depend on the [`du-t3`](https://crates.io/crates/du-t3) facade crate rather than `du-t3-core` directly; `du-t3` re-exports everything in `du-t3-core`.

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
