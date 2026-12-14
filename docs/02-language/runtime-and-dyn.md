# Runtime Interop, Lifetimes & `AsDynTrait`

`du-t3` is engineered so compile-time type-level invariants vanish at runtime (**zero runtime baggage**) while giving you full access to owned state, borrowed `'a` references, dynamic dispatch (`dyn`), and ordinary Rust types and traits.

---

## 1. Stateful `zstruct` Records (`Data<..., I>`)

Every `zstruct Dom<Params...>` emits a transparent wrapper newtype:

```rust,compiles
pub struct Data<Params..., I: Interface<Params...>>(pub I, PhantomData<...>);
```

- When `I` is a zero-sized type (ZST), `Data<..., I>` is **0 bytes**.
- When `I` holds runtime state (`NonNull<f32>`, `Vec<CellOf<C>>`, `&'a str`), `Data<..., I>` has the **exact same size and memory layout as `I`**.
- `Data` automatically provides `Data::new(inner: I) -> Self`, `Data::into_inner(self) -> I`, `as_inner(&self) -> &I`, `as_inner_mut(&mut self) -> &mut I`, `Deref<Target = I>`, and `DerefMut`.

### Example — Stateful Storage with Default Methods (`examples/tensor`)

```rust,compiles
du_t3::setup!();

du_t3::program! {
    zstruct BufferStorage<N: Size::AsTrait> {
        /// Receiverless or `&self`/`&mut self`/`self` methods all work:
        fn as_ptr(&self) -> *const f32;
        fn as_slice(&self) -> &[f32];
        fn get_idx(&self, idx: SafeIndex<N>) -> &f32;
        fn as_ref_storage(&self) -> BufferRef<'_, N, f32>;

        /// Default methods inherited automatically by every `Interface` witness:
        fn len(&self) -> usize {
            self.as_slice().len()
        }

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

## 2. Stateful `zenum` Values (Inductive Runtime Structures)

When a runtime container's shape itself is inductive — such as a schema-indexed database row or column set — put runtime fields directly on `zenum` constructors instead of boxing elements into `Vec<Box<dyn ...>>`:

```rust,compiles
du_t3::program! {
    /// A runtime row whose GADT index `S` is the exact table schema.
    zenum Row: <S: TVec::AsTrait<ColSpec::AsType>> -> Type {
        Empty => Row::AsTrait<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::AsTrait,
            Tail: TVec::AsTrait<ColSpec::AsType>,
            Rest: Row::AsTrait<S = Tail>,
        > {
            value: CellOf<Head>,
            rest: Rest,
        } => Row::AsTrait<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }
}
```

Every stateful constructor gets a generated **`pub fn new(...) -> Self`** that hides `_dtt_phantom`, and all declared fields are `pub` for direct zero-cost struct field access (`row.value`, `row.rest`):

```rust,compiles
// Constructing a 2-column row (`[i64, Option<f32>]`) with zero heap indirection:
let row = Row::Cons::new(42_i64, Row::Cons::new(Some(9.5_f32), Row::Empty));
let id: i64 = row.value;
let score: Option<f32> = row.rest.value;
```

---

## 3. Automatic Object-Safe `AsDynTrait`

For every `zstruct Dom<'a..., Params...>`, `du_t3::program!` automatically inspects all `fn` items, collects every **dyn-compatible** method (`&self` / `&mut self` without generic method parameters or by-value `Self` outside the receiver), and emits:

```rust,compiles
pub trait AsDynTrait<'a..., Params...> { /* dyn-compatible methods */ }
impl<'a..., Params..., T: AsTrait<'a..., Params...>> AsDynTrait<'a..., Params...> for T { ... }
```

### Example A — Uniform Erased View Over Typed Column Buffers (`examples/registry`)

In `examples/registry`, each column stores a homogeneous `Vec<CellOf<C>>` (`Vec<i64>`, `Vec<Option<f32>>`, `Vec<String>`, `Vec<bool>`) inside `ColumnView::Data<ColumnBuf<C>>`. Without writing a single extra trait or `impl`, every column automatically coerces to `&dyn ColumnView::AsDynTrait`:

```rust,compiles
du_t3::program! {
    zstruct ColumnView {
        fn col_name(&self) -> &'static str;
        fn kind_tag(&self) -> &'static str;
        fn is_nullable(&self) -> bool;
        fn row_count(&self) -> usize;
        fn format_cell(&self, row: usize) -> Option<String>;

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

/// Heterogeneous inspection works on `&dyn ColumnView::AsDynTrait` with zero extra glue:
pub fn print_columns(views: &[&dyn ColumnView::AsDynTrait]) -> Vec<String> {
    views.iter().map(|v| v.summary()).collect()
}
```

### Example B — Owned & Borrowed Tensor Storage Behind One `dyn` View (`examples/tensor`)

In `examples/tensor`, `Tensor::as_dyn(&self) -> &dyn BufferStorage::AsDynTrait<BufLen>` erases whether a tensor owns a `Buffer<BufLen, f32>` or borrows a `BufferRef<'a, BufLen, f32>`, while **keeping the compile-time capacity `BufLen` in the trait type**!

Non-dyn-compatible methods (generic methods or by-value `self` methods) remain callable on `Dom::AsTrait` and `Dom::Data` while being cleanly excluded from `Dom::AsDynTrait`.

---

## 4. First-Class Lifetimes (`'a`)

Lifetimes are first-class parameters across `zenum`, `zstruct`, `decl zfn`, `zfn`, `impl<'a, ...> Dom<'a, ...>`, and attachments — always ordered **before** type parameters:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zstruct SliceView<'a, N: TNat::AsTrait> {
        fn as_slice(&self) -> &'a [u8];
        fn tag(&self) -> &'a str;
    }
}

pub struct BorrowedPacket<'a> {
    tag: &'a str,
    bytes: &'a [u8],
}

impl<'a, N: TNat::AsTrait> SliceView::Interface<'a, N> for BorrowedPacket<'a> {
    fn as_slice(&self) -> &'a [u8] { self.bytes }
    fn tag(&self) -> &'a str { self.tag }
}

pub fn inspect_packet<'a, N: TNat::AsTrait>(
    pkt: &SliceView::Data<'a, N, BorrowedPacket<'a>>,
) -> (&'a str, usize) {
    (pkt.tag(), pkt.as_slice().len())
}
```

Because `SliceView::Data<'a, N, BorrowedPacket<'a>>` is an ordinary Rust struct carrying `'a`, `rustc`'s borrow checker enforces all lifetime rules verbatim.

---

## 5. Runtime Reification (`Reify` and Pure-`zstruct` Carriers)

### Option A — Standard Library `const` `Reify` Helpers

| Domain | Reification Helper | Runtime Result |
|---|---|---|
| `TBool` | `TBool::to_bool::<B>()` / `<B as TBool::Reify>::VALUE` | `const bool` |
| `TNat` | `TNat::to_usize::<N>()` / `<N as TNat::Reify>::VALUE` | `const usize` |
| `TOrdering` | `TOrdering::to_ordering::<O>()` | `const core::cmp::Ordering` |
| `TFin` | `TFin::to_usize::<I>()`, `TFin::bound::<I>()` | `const usize` |
| `TVec` | `TNat::to_usize::<V::N>()` | `const usize` |

### Option B — Zero-Plain-Trait Reification via `zstruct` + `zfn` (`examples/tensor`)

You can project *any* custom DTT type into runtime constants or `Vec<usize>` without writing a single plain Rust `trait` — just define a tiny `zstruct` carrier and a `zfn` returning inline struct literals:

```rust,compiles
du_t3::program! {
    zstruct USize {
        const SIZE: usize;
    }

    zfn NatToUSize<N: TNat::AsTrait>: USize::AsTrait {
        use du_t3::std::TNat::intro::*;
        match N {
            Zero => USize::AsTrait { const SIZE: usize = 0; },
            Succ<K: TNat::AsTrait> => {
                let Prev: USize::AsTrait = NatToUSize::Call<K>;
                USize::AsTrait { const SIZE: usize = 1 + Prev::SIZE; }
            },
        }
    }
}

pub const fn nat_usize<N: TNat::AsTrait>() -> usize
where
    (): NatToUSize::CanCall<N>,
{
    <NatToUSize::Call<N> as USize::AsTrait>::SIZE
}
```

---

## 6. Mixing Ordinary Rust Types, Traits & Pass-Through Items

Parameters inside `du_t3::program!` accept ordinary Rust types (bounded or unbounded), and `impl Dom { ... }` accepts pass-through Rust items (`pub trait`, `impl`, `pub fn`, `pub const`, `pub type`) emitted straight into `pub mod Dom`:

```rust,compiles
du_t3::program! {
    zstruct Wrapper<T> {
        fn describe() -> &'static str;
    }

    zfn KeepClone<T: Clone, N: TNat::AsTrait>: TNat::AsTrait {
        N
    }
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

**Fix**: call `&self` / `&mut self` methods through `&dyn Handler::AsDynTrait`, or accept `T: Handler::AsTrait` when you need generic or `self`-consuming methods.

### Mistake 2 — Escaping a Short-Lived Borrow Into `'static`

```rust,does_not_compile
fn needs_static(_: SliceView::Data<'static, TNat::Zero, BorrowedPacket<'static>>) {}

fn short(tag: &str, bytes: &[u8]) {
    needs_static(SliceView::Data::new(BorrowedPacket { tag, bytes }));
}
```

`rustc` rejects it with **`E0521`** (`borrowed data escapes outside of function`). Parameterize the callee over `'a` or pass `'static` slices.
