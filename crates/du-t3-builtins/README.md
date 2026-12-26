# `du-t3-builtins`

Zero-`syn` literal proc-macros for [`du-t3`](https://crates.io/crates/du-t3):

- Peano literals: `builtin_nat_lit!`, `builtin_fin_lit!`
- Fixed-width unsigned integer literals (4–4096 bits): `builtin_uint_lit!`
- Type-level UTF-8 byte-string literals: `builtin_str_lit!`
- Arbitrary-precision unsigned & signed radix literals: `builtin_{nn_,}{bin,oct,dec,hex}_lit!`

Users should depend on the [`du-t3`](https://crates.io/crates/du-t3) facade crate, which re-exports all twelve macros directly under `du_t3::*`.

- **Repository:** <https://github.com/levzlotnik/du-t3>
- **Documentation:** <https://levzlotnik.github.io/du-t3/>

## License

Dual-licensed under either of [Apache-2.0](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-APACHE) or [MIT](https://github.com/levzlotnik/du-t3/blob/main/LICENSE-MIT), at your option.
