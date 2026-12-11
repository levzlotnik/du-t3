# Runtime Interop, Lifetimes & `AsDynTrait`

`du-t3` is designed so compile-time type-level invariants vanish at runtime ("zero runtime baggage") while giving you full access to owned state, borrowed `'a` references, dynamic dispatch (`dyn`), and ordinary Rust traits.

---

## 1. Stateful `zstruct` Records (`Data<..., I>`)

Every `zstruct Dom<Params...>` emits a transparent newtype:

```rust
pub struct Data<Params..., I: Interface<Params...>>(pub I, PhantomData<...>);
```

- When `I` is a zero-sized type (ZST), `Data<..., I>` is **0 bytes**.
- When `I` holds real runtime state (`Vec<f32>`, `&'a str`, file handles, buffers), `Data<..., I>` has the **exact same size and layout as `I`**.
- `Data` automatically provides `Data::new(inner: I) -> Self`, `Data::into_inner(self) -> I`, `as_inner(&self) -> &I`, `as_inner_mut(&mut self) -> &mut I`, `Deref<Target = I>`, and `DerefMut`.

```rust
du_t3::setup!();
use du_t3::std::{TList, TNat};

du_t3::program! {
    zstruct TensorBuf<S: TList::AsTrait<TNat::AsType>> {
        fn len(&self) -> usize;
        fn as_slice(&self) -> &[f32];
        fn as_mut_slice(&mut self) -> &mut [f32];

        /// Default body inherited by every `Interface` implementation.
        fn sum(&self) -> f32 {
            self.as_slice().iter().copied().sum()
        }
    }
}
```

Supported receiver forms inside `zstruct`:
- Receiverless associated `fn name(...) -> R`
- `&self`, `&mut self`, `self`, `mut self`, `&'a self`, `&'a mut self`

---

## 2. Automatic Object-Safe `AsDynTrait`

For every `zstruct Dom<'a..., Params...>`, `du_t3::program!` automatically inspects its `fn` items, collects every **dyn-compatible** method (`&self` / `&mut self` without generic method parameters or `Self` by value in non-receiver positions), and emits:

```rust
pub trait AsDynTrait<'a..., Params...> { /* dyn-compatible methods */ }
impl<'a..., Params..., T: AsTrait<'a..., Params...>> AsDynTrait<'a..., Params...> for T { ... }
```

This lets you store heterogeneous `du-t3` records in ordinary Rust collections — as in `examples/registry`:

```rust
/// Heterogeneous runtime column storage backed by a type-level `TVec<ColSpec, N>` schema.
pub struct TableRegistry<S: TVec::AsTrait<ColSpec::AsType>> {
    columns: Vec<Box<dyn ColSpec::AsDynTrait>>,
    _schema: PhantomData<S>,
}
```

Non-dyn-compatible methods (such as generic methods or `self`-consuming methods) remain available on `Dom::AsTrait` and `Dom::Data` while being cleanly excluded from `Dom::AsDynTrait` (calling them through `dyn AsDynTrait` produces `E0599`).

---

## 3. First-Class Lifetimes (`'a`)

Lifetimes are first-class parameters across `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl<'a, ...> Dom<'a, ...>`, and attachments, always ordered **before** type parameters:

```rust
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zstruct Transport<'a, S: State::AsTrait> {
        fn peer(&self) -> &'a str;
        fn send_frame(&mut self, frame: &'a str);
    }
}

pub struct MemTransport<'a> {
    peer: &'a str,
    frames: Vec<&'a str>,
}

impl<'a, S: State::AsTrait> Transport::Interface<'a, S> for MemTransport<'a> {
    fn peer(&self) -> &'a str { self.peer }
    fn send_frame(&mut self, frame: &'a str) { self.frames.push(frame); }
}
```

Borrow checking works identically to hand-written Rust: attempting to smuggle a non-`'static` borrowed `Transport::Data<'a, ...>` into a `'static` slot fails cleanly with `E0521` (see `examples/protocol` for the full credit-indexed borrowed `Conn<'a, S>` handle).

---

## 4. Runtime Reification (`Reify`)

When runtime code needs the numeric/boolean value of a compile-time type index (for example allocating a `Vec<f32>` of length `Numel<S>` or bounds-checking a runtime `TFin` index), use the `const` reification helpers in `du_t3::std`:

| Domain | Reification Helper | Runtime Result |
|---|---|---|
| `TBool` | `TBool::to_bool::<B>()` / `<B as TBool::Reify>::VALUE` | `const bool` |
| `TNat` | `TNat::to_usize::<N>()` / `<N as TNat::Reify>::VALUE` | `const usize` |
| `TOrdering` | `TOrdering::to_ordering::<O>()` | `const core::cmp::Ordering` |
| `TFin` | `TFin::to_usize::<I>()`, `TFin::bound::<I>()` | `const usize` |
| `TVec` | `TNat::to_usize::<V::N>()` | `const usize` |

You can also attach your own `const` / `fn` Rust traits directly inside `impl Dom { ... }` (see [`macros-and-std.md`](macros-and-std.md)) to reify custom `zenum`s into any runtime representation.

---

## 5. Mixing Ordinary Rust Types & Traits

Parameters inside `du_t3::program!` do **not** require a DTT `: Type` wrapper — ordinary Rust types and trait bounds work out of the box:

```rust
du_t3::program! {
    /// Ordinary Rust trait bound on a `zfn` parameter.
    zfn KeepWithClone<T: Clone, N: TNat::AsTrait>: TNat::AsTrait {
        N
    }

    /// Unbounded ordinary Rust type parameter on a `zstruct`.
    zstruct Wrapper<T> {
        fn describe() -> &'static str;
    }
}
```

Pass-through Rust items (`pub trait`, `impl`, `pub fn`, `pub const`, `pub type`) placed inside `impl Dom { ... }` are emitted directly into `pub mod Dom`.

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Calling Non-Dyn-Compatible Methods Through `&dyn AsDynTrait`

Methods taking `self` by value (`fn consume(self) -> usize`) or generic method type parameters (`fn tagged<M>()`) stay on `Dom::AsTrait` and `Dom::Data`, but are excluded from the object-safe `Dom::AsDynTrait`:

```rust
/// Does NOT compile: `tagged` (generic) and `consume` (by-value `self`) are not on `AsDynTrait`.
fn use_dyn(h: &dyn Handler::AsDynTrait) {
    h.tagged::<u8>();
    h.consume();
}
```

`rustc` rejects both cleanly with **`E0599`**:

```text
error[E0599]: no method named `tagged` found for reference `&dyn Handler::AsDynTrait` in the current scope
error[E0599]: no method named `consume` found for reference `&dyn Handler::AsDynTrait` in the current scope
```

**Fix**: call `&self` / `&mut self` methods through `&dyn Handler::AsDynTrait`, or use a concrete `Handler::Data<Counter>` / generic `T: Handler::AsTrait` when you need by-value `consume(self)` or generic methods.

### Mistake 2 — Escaping a Short-Lived Borrow Into `'static`

Borrowed `'a` `zstruct` values obey Rust's standard borrow checker verbatim:

```rust
fn needs_static(_: Borrowed::Data<'static, StrRef<'static>>) {}

/// Does NOT compile: `s` does not live for `'static`.
fn short(s: &str) {
    needs_static(Borrowed::Data::new(StrRef(s)));
}
```

`rustc` rejects it with **`E0521`**:

```text
error[E0521]: borrowed data escapes outside of function
  --> src/lib.rs:21:18
   |
20 | fn short(s: &str) {
   |          - `s` is a reference that is only valid in the function body
21 |     needs_static(Borrowed::Data::new(StrRef(s)));
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ `s` escapes the function body here
   |                  argument requires that `'1` must outlive `'static`
```

**Fix**: pass a `&'static str` or parameterize the callee over `'a` (`fn accepts<'a>(_: Borrowed::Data<'a, StrRef<'a>>)`).
