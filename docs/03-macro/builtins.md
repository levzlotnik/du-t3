# Builtins (`du-t3-builtins`) & Domain-Attached Macros

`crates/du-t3-builtins` is a tiny, zero-`syn` proc-macro crate (`proc-macro2` + `quote` only) re-exported by `du-t3` that provides syntactic literal expanders for Peano naturals and bounded `Fin` indices.

---

## 1. `builtin_nat_lit!(n, ZeroPath, SuccPath)`

Expands an unsuffixed non-negative integer literal `n` (`0..=256`, decimal / `0x` / `0o` / `0b` / `_`-separated) into `n` layers of `SuccPath` around `ZeroPath`:

```rust
// builtin_nat_lit!(0, Nat::Zero, Nat::Succ)  =>  Nat::Zero
// builtin_nat_lit!(3, Nat::Zero, Nat::Succ)  =>  Nat::Succ<Nat::Succ<Nat::Succ<Nat::Zero>>>
```

- **Bounds cap (`MAX_LITERAL = 256`)**: Prevents a mistyped literal (like `100000`) from emitting a giant type that blows past `rustc`'s recursion limit. Values `> 256`, negative numbers, floats, suffixed literals (`3usize`), or wrong arities emit a spanned `compile_error!`.
- **Opaque-group unwrapping (`unwrap_opaque`)**: When called from inside a `macro_rules!` wrapper with `$n:literal`, `rustc` wraps the fragment in an invisible `Delimiter::None` group. `du-t3-builtins` unwraps invisible groups automatically so `Nat::lit!(3)` works seamlessly through `macro_rules!`.

---

## 2. `builtin_fin_lit!(i below n, FZeroPath, FSuccPath, ZeroPath, SuccPath)`

Expands `i below n` into `i` layers of `FSuccPath` around `FZeroPath<(n - i - 1) layers of SuccPath around ZeroPath>`:

```rust
// 0 below 1  =>  FZero<Zero>
// 0 below 3  =>  FZero<Succ<Succ<Zero>>>
// 2 below 5  =>  FSucc<FSucc<FZero<Succ<Succ<Zero>>>>>
```

- Enforces `i < n` at macro-expansion time (rejecting `5 below 5` or `0 below 0` with a spanned `compile_error!` pointing at the index token).
- Both `i` and `n` obey `MAX_LITERAL = 256`.

---

## 3. Authoring `$crate`-Relative Domain Macros

Inside `impl Dom { ... }`, attach a `pub macro_rules!` wrapper that passes `$crate`-qualified paths so downstream crates can invoke `MyCrate::Dom::lit!(...)` with **zero imports**:

```rust
du_t3::program! {
    zenum Counter {
        Zero,
        Succ<N: Counter::AsTrait>,
    }

    impl Counter {
        pub macro_rules! lit {
            ($n:literal) => {
                ::du_t3::builtin_nat_lit!($n, $crate::Counter::Zero, $crate::Counter::Succ)
            };
        }
    }
}
```

### How `emit/macro_def.rs` Handles Visibility

- **Private `macro_rules! name { ... }`**: emitted directly inside `pub mod Dom`.
- **Public `pub macro_rules! name { ... }`**: emitted at the enclosing item level as `#[doc(hidden)] #[macro_export] macro_rules! __du_t3_<Dom>_<name>_<hash> { ... }` and re-exported inside `pub mod Dom` as `pub use $crate::__du_t3_<Dom>_<name>_<hash> as name;`. The hash suffix guarantees two domains in the same crate can both define `pub macro_rules! lit` without colliding at the crate root.
