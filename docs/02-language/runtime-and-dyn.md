# Runtime Interop, Lifetimes & `AsDynTrait`

`du-t3` is engineered so compile-time type-level invariants vanish at runtime (**zero runtime baggage**) while giving you full access to owned state, borrowed `'a` references, dynamic dispatch (`dyn`), and ordinary Rust types and traits.

---

## 1. Stateful `zstruct` Records (`Data<..., I>`)

Every `zstruct Dom<Params...>` emits a transparent wrapper newtype:

```rust,compiles
pub struct Data<Params..., I: Interface<Params...>>(pub I, PhantomData<...>);
```

- When `I` is a zero-sized type (ZST), `Data<..., I>` is **0 bytes**.
- When `I` holds runtime state (`Vec<f32>`, `&'a str`, `NonNull<...>`), `Data<..., I>` has the **exact same size and memory layout as `I`**.
- `Data` automatically provides `Data::new(inner: I) -> Self` (a `const fn`), `Data::into_inner(self) -> I`, `as_inner(&self) -> &I`, `as_inner_mut(&mut self) -> &mut I`, `Deref<Target = I>`, and `DerefMut`.

### Calling `zstruct` Methods

Record methods are declared on `Dom::Interface` (with defaults kept) and forwarded bodylessly onto `Dom::Value` / `Dom::Expr` / `Dom::AsDynTrait`, with a forwarding `impl Value for Data`. Three call styles cover everything:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zstruct SliceView<'a, N: TNat::Value> {
        fn as_slice(&self) -> &'a [u8];
        fn tag(&self) -> &'a str;

        /// Default method inherited by every witness:
        fn describe(&self) -> String {
            format!("{}:{}", self.tag(), self.as_slice().len())
        }
    }
}

pub struct BorrowedPacket<'a> {
    tag: &'a str,
    bytes: &'a [u8],
}

impl<'a, N: TNat::Value> SliceView::Interface<'a, N> for BorrowedPacket<'a> {
    fn as_slice(&self) -> &'a [u8] { self.bytes }
    fn tag(&self) -> &'a str { self.tag }
}

pub fn inspect_packet<'a, N: TNat::Value>(
    pkt: &SliceView::Data<'a, N, BorrowedPacket<'a>>,
) -> (&'a str, usize) {
    use SliceView::AsDynTrait as _; // dyn-compatible record methods resolve through AsDynTrait
    (pkt.tag(), pkt.as_slice().len())
}

#[test]
fn data_derefs_to_inner_and_traits_resolve() {
    let pkt = BorrowedPacket { tag: "hdr", bytes: &[1, 2, 3] };
    let view: SliceView::Data<'_, TNat::Zero, BorrowedPacket<'_>> =
        SliceView::Data::new(pkt);
    assert_eq!(inspect_packet(&view), ("hdr", 3));
    use SliceView::AsDynTrait as _;
    assert_eq!(view.describe(), "hdr:3");
    let inner: &BorrowedPacket = view.as_inner();
    assert_eq!(inner.tag, "hdr");
}
```

Three rules to remember:

1. **`&self` / `&mut self` methods on `Data`**: bring `Dom::AsDynTrait` into scope (`use Dom::AsDynTrait as _;`) — method resolution then resolves every dyn-compatible method (including default methods) through `Data`'s blanket `AsDynTrait` impl. For non-dyn-compatible generic or by-value `self` methods (`h.consume()`, `h.tagged::<u8>()`), bring `Dom::Value` into scope (`use Dom::Value as _;`).
2. **Receiverless methods**: call through the judgement — `<H as Handler::Value>::kind()`.
3. **Plain field access** works through `Deref` (`h.hits += 1`) because `Data` derefs to `I`.

Because `SliceView::Data<'a, N, BorrowedPacket<'a>>` is an ordinary Rust struct carrying `'a`, `rustc`'s borrow checker enforces all lifetime rules verbatim.

---

## 2. Stateful `zenum` Values (Inductive Runtime Structures)

When a runtime container's shape itself is inductive — such as a schema-indexed database row or a length-indexed cell chain — put runtime fields directly on `zenum` constructors instead of boxing elements into `Vec<Box<dyn ...>>`:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// A runtime linked list of `u32` cells indexed by exact length `N`.
    zenum Cells: <N: TNat::Value> -> Type {
        /// The empty cell chain (stays a ZST unit struct).
        Nil => Cells::Value<N = TNat::Zero>,

        /// One `u32` cell followed by the rest of the chain.
        More<K: TNat::Value, Rest: Cells::Value<N = K>> {
            value: u32,
            rest: Rest,
        } => Cells::Value<N = TNat::Succ<K>>,
    }
}

#[test]
fn stateful_zenum_fields_and_new() {
    // Constructing a 2-cell chain with zero heap indirection (the index `K`
    // is pinned by turbofish; container builders like the registry's `row!`
    // macro pin it from the expected row type instead):
    let cells = Cells::More::<TNat::Succ<TNat::Zero>, _>::new(
        7,
        Cells::More::<TNat::Zero, _>::new(9, Cells::Nil),
    );
    assert_eq!(cells.value, 7);
    assert_eq!(cells.rest.value, 9);
}
```

Every stateful constructor gets a generated **`pub fn new(...) -> Self`** that hides `_dtt_phantom`, and all declared fields are `pub` for direct zero-cost struct field access (`cells.value`, `cells.rest`). This is exactly how `Row` and `Columns` are built in [`examples/registry`](../03-patterns-and-examples/example-registry.md) (via its `row![]` builder macro).

---

## 3. Automatic Object-Safe `AsDynTrait`

For every `zstruct Dom<'a..., Params...>`, `du_t3::program!` automatically inspects all `fn` items, collects every **dyn-compatible** method (`&self` / `&mut self` without generic method parameters or by-value `Self` outside the receiver), and emits:

```rust,compiles
pub trait AsDynTrait<'a..., Params...> { /* dyn-compatible methods */ }
impl<'a..., Params..., T: Value<'a..., Params...>> AsDynTrait<'a..., Params...> for T { ... }
```

Because of that blanket impl, **every** `Dom::Value` witness coerces to `&dyn Dom::AsDynTrait<...>` with zero extra glue — no hand-written `impl`, no `Box`, no wrapper.

### Example A — Uniform Erased View Over Typed Column Buffers (`examples/registry`)

In `examples/registry`, each column stores a homogeneous `Vec<CellOf<C>>` (`Vec<i64>`, `Vec<Option<f32>>`, `Vec<String>`, `Vec<bool>`) inside `ColumnView::Data<ColumnBuf<C>>`. Every column automatically coerces to `&dyn ColumnView::AsDynTrait`, and heterogeneous inspection is a one-liner:

```rust,compiles
du_t3::program! {
    zstruct ColumnView {
        fn col_name(&self) -> &'static str;
        fn kind_tag(&self) -> &'static str;
        fn is_nullable(&self) -> bool;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;

        /// Default methods are dyn-compatible too, so `summary` lands in
        /// `AsDynTrait` automatically:
        fn summary(&self) -> String {
            format!(
                "{}:{} (nullable={}, rows={})",
                self.col_name(),
                self.kind_tag(),
                self.is_nullable(),
                self.row_count(),
            )
        }
    }
}

/// Heterogeneous inspection works on `&dyn ColumnView::AsDynTrait`:
pub fn print_columns(views: &[&dyn ColumnView::AsDynTrait]) -> Vec<String> {
    views.iter().map(|v| v.summary()).collect()
}
```

(`examples/registry/src/table.rs` does exactly this: `TableRegistry::describe_schema` visits every column through `&dyn ColumnView::AsDynTrait` and calls the inherited `summary()`.)

### Example B — Owned & Borrowed Tensor Storage Behind One `dyn` View (`examples/tensor`)

In `examples/tensor`, `Tensor::as_dyn(&self) -> &dyn BufferStorage::AsDynTrait<BufLen>` erases whether a tensor owns a `Buffer<BufLen, f32>` or borrows a `BufferRef<'a, BufLen, f32>`, while **keeping the compile-time capacity `BufLen` in the trait type**:

```rust,compiles
// From examples/tensor/src/lib.rs:
//   storage: &dyn BufferStorage::AsDynTrait<N>,
//   assert_eq!(storage_at(a.as_dyn(), safe_idx!(4 below 6)), 5.0);
```

Non-dyn-compatible methods (generic methods or by-value `self` methods) remain callable on `Dom::Data` while being cleanly excluded from `Dom::AsDynTrait`.

---

## 4. First-Class Lifetimes (`'a`)

Lifetimes are first-class parameters across `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl<'a, ...> zenum|zstruct Dom<'a, ...>`, and attachments — always ordered **before** type parameters. The `SliceView` example in section 1 already exercises the full loop: `zstruct SliceView<'a, N: TNat::Value>`, `impl<'a, N: TNat::Value> SliceView::Interface<'a, N> for BorrowedPacket<'a>`, and `SliceView::Data<'a, N, BorrowedPacket<'a>>` as an ordinary borrowed-carrying Rust struct. The `du_t3::std::TList`/`TVec` domains and `crates/du-t3-corpus/src/lifetimes.rs` (`Borrowed::Data::new(StrRef(s))`, `Box<dyn Borrowed::AsDynTrait<'a>>`) show the same pattern at library scale.

---

## 5. Runtime Reification (`Reify` and Pure-`zstruct` Carriers)

### Option A — Standard Library `const` `Reify` Helpers

| Domain | Reification Helper | Runtime Result |
|---|---|---|
| `TBool` | `TBool::to_bool::<B>()` / `<B as TBool::Reify>::VALUE` | `const bool` |
| `TNat` | `TNat::to_usize::<N>()` / `<N as TNat::Reify>::VALUE` | `const usize` |
| `TOrdering` | `TOrdering::to_ordering::<O>()` / `<O as TOrdering::Reify>::VALUE` | `const core::cmp::Ordering` |
| `TFin` | `TFin::to_usize::<I>()`, `TFin::bound::<I>()` | `const usize` |
| `TVec` | `TNat::to_usize::<V::N>()` | `const usize` |

### Option B — Zero-Plain-Trait Reification via `zstruct` + `zfn` (`examples/tensor`)

You can project *any* custom DTT type into runtime constants without writing a single plain Rust `trait` — just define a tiny `zstruct` carrier and a `zfn` returning inline struct literals (this is the real `examples/tensor/src/size.rs` `USize` bridge):

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Compile-time `usize` carrier.
    zstruct USize {
        /// The compile-time `usize` value.
        const SIZE: usize;
    }

    /// Bridges any Peano natural `N: TNat` (`>= 0`) into a `USize` carrier.
    zfn NatToUSize<N: TNat::Value>: USize::Value {
        use TNat::intro::*;
        match N {
            Zero => USize::Value {
                const SIZE: usize = 0;
            },
            Succ<K: TNat::Value> => {
                let Prev: USize::Value = NatToUSize<K>;
                USize::Value {
                    const SIZE: usize = 1 + <Prev as USize::Value>::SIZE;
                }
            },
        }
    }
}

/// Runtime element count of `N` — projects the DTT computation into a plain
/// `usize` with zero plain-Rust traits:
#[inline]
pub fn nat_usize<N>() -> usize
where
    N: TNat::Value,
    NatToUSize<N>: USize::Expr,
{
    <NatToUSize<N> as USize::Expr>::SIZE
}

#[test]
fn reify_carrier_projects_to_usize() {
    assert_eq!(nat_usize::<TNat::lit!(6)>(), 6);
}
```

In plain Rust outside `du_t3::program!`, the bound `NatToUSize<N>: USize::Expr` is all a generic function needs to call `NatToUSize<N>` and project `<NatToUSize<N> as USize::Expr>::SIZE` (inside `du_t3::program!`, write `NatToUSize<N>: USize::Value` and `<NatToUSize<N> as USize::Value>::SIZE` and the macro lowers both automatically — see [Functions & Compute Blocks](zfn.md#calling-a-zfn-the-four-handles)).

---

## 6. Mixing Ordinary Rust Types, Traits & Pass-Through Items

Parameters inside `du_t3::program!` accept ordinary Rust types (bounded or unbounded — e.g. `zfn KeepClone<T: Clone, ...>` or `zenum Tagged<K: core::fmt::Debug>`), `impl zenum|zstruct Dom { ... }` accepts pass-through Rust items (`pub trait`, `impl`, `pub fn`, `pub const`, `pub type`, `pub macro_rules!`) emitted straight into `pub mod Dom`, and top-level regular Rust `fn` / `impl` / `unsafe impl` items inside `du_t3::program!` rewrite `:=`, `Eval<L> = R`, `where ZfnApp: Dom::Value<...>`, and `<ZfnApp as Dom::Value>::item` automatically:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zstruct Wrapper<T> {
        fn describe() -> &'static str;
    }

    zfn KeepClone<T: Clone, N: TNat::Value>: TNat::Value {
        N
    }
}
```

---

## 7. Runtime Typestate Handles (Indexed Impls & Equality Gates)

A runtime handle such as `Tx<'a, Mode, Depth>` carries its state in type
parameters bounded by `Dom::Value`:

```rust,compiles
pub struct Tx<'a, M: TxMode::Value, D: TNat::Value> {
    /* ... */
}
```

Two rules keep the typestate sound:

1. **Index-changing operations live in an impl on the indexed form.** Do not
   simulate a state transition with a boolean gate: the return type would still
   mention the old index.

   ```rust,compiles
   impl<'a, M: TxMode::Value, D: TNat::Value> Tx<'a, M, TNat::Succ<D>> {
       pub fn rollback_savepoint(self) -> Tx<'a, M, D> {
           /* ... */
       }
   }
   ```

   `rollback_savepoint` is then *absent* at `TNat::Zero`, so misuse is an
   ordinary Rust method-resolution error (and a `compile_fail` doctest).

2. **Never write `D: IsDefEq<T>` directly on a `Value`-typed parameter in plain
   Rust.** `D: TNat::Value` already pins the canonical normal form of `D`;
   adding `D: IsDefEq<TNat::Zero>` demands a second, conflicting normal-form
   equality and rustc reports `E0284` on the `TNat::Value` bound (preempted by
   the driver's `value_param_def_eq` diagnostic). Use one of three clean
   encodings instead:

   - **Inside `du_t3::program!`:** write `where D := TNat::Zero` (auto-flipped
     when the RHS is concrete or an expression) or `where TNat::EqNat<D, TNat::Zero> := TBool::True`.
   - **Specialized `impl` head:** `impl<'a, M: TxMode::Value> Tx<'a, M, TNat::Zero> { pub fn commit(self) { ... } }`.
   - **Plain Rust outside `du_t3::program!`:** flip to `TNat::Zero: IsDefEq<D>`
     or gate with a boolean `zfn` application:

   ```rust,compiles
   pub fn commit(self)
   where
       TNat::EqNat<D, TNat::Zero>: IsDefEq<TBool::True>,
   {
       /* ... */
   }
   ```

---

## Common Mistakes & Compiler Outputs

### Mistake 1 — Calling Non-Dyn-Compatible Methods Through `&dyn AsDynTrait`

```rust,does_not_compile
fn use_dyn(h: &dyn Handler::AsDynTrait) {
    h.tagged::<u8>(); // generic method — excluded from AsDynTrait
    h.consume();      // by-value `self` — excluded from AsDynTrait
}
```

`rustc` rejects both cleanly with **`E0599`**:

```text
error[E0599]: no method named `tagged` found for reference `&dyn Handler::AsDynTrait` in the current scope
error[E0599]: no method named `consume` found for reference `&dyn Handler::AsDynTrait` in the current scope
```

**Fix**: call `&self` / `&mut self` methods through `&dyn Handler::AsDynTrait`, or accept `H: Handler::Data<...>` / a concrete witness when you need generic or `self`-consuming methods.

### Mistake 2 — Forgetting the Record Trait in Scope

```rust,does_not_compile
fn inspect(pkt: &SliceView::Data<'_, TNat::Zero, BorrowedPacket<'_>>) -> usize {
    pkt.as_slice().len() // E0599: items from traits can only be used if the trait is in scope
}
```

**Fix**: add `use SliceView::AsDynTrait as _;` (see section 1).

### Mistake 3 — Escaping a Short-Lived Borrow Into `'static`

```rust,does_not_compile
fn needs_static(_: SliceView::Data<'static, TNat::Zero, BorrowedPacket<'static>>) {}

fn short(tag: &str, bytes: &[u8]) {
    needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }));
}
```

`rustc` rejects it with **`E0521`** (`borrowed data escapes outside of function`). Parameterize the callee over `'a` or pass `'static` slices.