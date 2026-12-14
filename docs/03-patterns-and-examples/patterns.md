# Practical DTT Design Patterns

Because `du-t3` compiles straight into stable Rust traits, its sweet spot is pairing **sealed compile-time invariants** with **plain, zero-overhead runtime Rust data**. This cookbook distills six battle-tested design patterns taken directly from the workspace's two flagship multi-file crates: **[`examples/tensor`](example-tensor.md)** and **[`examples/registry`](example-registry.md)**.

---

## Pattern 1 — Make Invalid States Unrepresentable in the Index Type

Instead of guarding runtime constructors with `assert!(len > 0)` or returning `Option` from every lookup, pick a `zenum` index whose constructors rule out the invalid state structurally:

```rust,compiles
du_t3::setup!();

du_t3::program! {
    /// Strictly positive dimensions (`>= 1`): a zero-sized axis cannot even be formed!
    zenum Size {
        One,
        Succ<S: Size::AsTrait>,
    }

    /// Bounded 0-based index strictly below `S` (`0 .. S`): out-of-bounds indices cannot exist!
    zenum DimIdx: <S: Size::AsTrait> -> Type {
        IZero<S: Size::AsTrait> => DimIdx::AsTrait<S = S>,
        ISucc<K: Size::AsTrait, I: DimIdx::AsTrait<S = K>>
            => DimIdx::AsTrait<S = Size::Succ<K>>,
    }
}
```

### Why This Beats Runtime Validation
- **Allocation without positivity checks**: `alloc_raw<N: Size::AsTrait, T>()` in `examples/tensor/src/buffer.rs` never has to guard against `len == 0` because `Size` has no `Zero` constructor.
- **Indexing without bounds checks**: `Buffer::get<I: DimIdx::AsTrait<S = N>>(&self) -> &T` proves `0 <= I < N` purely in the type system.
- **Impossible arms become `=> !`**: Whenever a function accepts `V: TVec::AsTrait<T, N = TNat::Succ<K>>`, the `VNil` arm is written `VNil<T> => !` — no `unreachable!()` and no dummy default value.

```rust,does_not_compile
// Neither of these can even be named — rejected before codegen:
type ZeroAxis    = Size::lit!(0);
type OutOfBounds = DimIdx::lit!(3 below 3);
```

---

## Pattern 2 — Capability / "Friends" Modules to Quarantine `unsafe`

When you want C-level zero-bounds-check raw-pointer speed **without** sprinkling `unsafe` across every algorithm:

```mermaid
flowchart LR
    span["<code>span.rs</code> (friends module)<br/>private <code>SafeIndex&lt;N&gt;</code> field<br/>only minted by <code>du-t3</code>-checked paths"]
    buf["<code>buffer.rs</code> (ONLY <code>unsafe</code>)<br/>1D <code>Buffer&lt;N, T&gt;</code><br/><code>Index&lt;SafeIndex&lt;N&gt;&gt;</code>"]
    ops["<code>tensor.rs</code> + <code>ops.rs</code> (100% SAFE)<br/><code>for (d, s) in out.layout_span().zip(a.layout_span()) { out[d] = a[s]; }</code>"]

    span -- "unforgeable capability" --> buf
    span -- "yields SafeIndex" --> ops
    buf -- "safe Index impl" --> ops
```

1. **Private capability struct** (`span.rs`): `SafeIndex<N>` stores a private `raw: usize` with **zero public or `pub(crate)` constructors**. Only `SafeIndex::from_dim_idx<I: DimIdx<S = N>>()` and span iterators gated by `Size::Le::Call<Cosize, BufLen>: IsDefEq<TBool::True>` can mint one:
   ```rust,compiles
   pub struct SafeIndex<N: Size::AsTrait> {
       raw: usize,
       _cap: PhantomData<N>,
   }

   impl<N: Size::AsTrait> SafeIndex<N> {
       pub fn from_dim_idx<I>() -> Self
       where
           I: DimIdx::AsTrait<S = N>,
           (): DimIdx::ToUSize::CanCall<I>,
       {
           Self { raw: idx_of::<I>(), _cap: PhantomData }
       }
   }
   ```
2. **Dumb 1D `unsafe` storage** (`buffer.rs`): `Buffer<N, T>` knows nothing about shapes or strides — it simply trusts `SafeIndex<N>` in `Index<SafeIndex<N>>` to perform one unchecked pointer addition.
3. **100% safe kernels** (`tensor.rs`, `ops.rs`): `to_contiguous`, `add`, and `matmul` walk span iterators in plain safe Rust — zero `unsafe`, zero bounds checks, zero `assert!`s.

---

## Pattern 3 — Factor & Resolve Concrete Rust Representations Once

When a runtime Rust type depends on multiple compile-time choices (for example `ColKind × Nullable`), avoid an $M \times N$ explosion of match arms by factoring each dimension into a `zstruct` + `zfn`, then resolving the final Rust representation **once**:

```rust,compiles
du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    /// Factored nullability wrapper: maps `T` -> `Option<T>` or `T` plus its formatter.
    zstruct NullableType {
        type Ty;
        const IS_NULLABLE: bool;
        fn format_value(cell: &Self::Ty) -> String;
    }

    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::AsTrait>: NullableType::AsTrait {
        match Nullable {
            TBool::True => NullableType::AsTrait {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(v) => v.to_string(),
                        None => String::from("NULL"),
                    }
                }
            },
            TBool::False => NullableType::AsTrait {
                type Ty = T;
                const IS_NULLABLE: bool = false;
                fn format_value(cell: &T) -> String {
                    cell.to_string()
                }
            },
        }
    }
}
```

Then `ColKind::Repr<Self, Nullable>` needs only 4 arms (one per `ColKind`), binding `let NullTy: NullableType::AsTrait = WrapType::Call<f32, Nullable>;` inside a compute block! Every downstream buffer (`ColumnBuf<C>`), row (`Row`), and lens (`ColLens`) uses `CellOf<C>` and **never branches on nullability again**.

---

## Pattern 4 — Stateful Schema-Indexed `zenum`s Instead of `Vec<Box<dyn ...>>`

When the number and types of runtime slots are known from a type-level schema `S: TVec<...>`, store them directly in a **stateful `zenum`**:

```rust,compiles
du_t3::program! {
    /// Each `Cons` carries one strongly-typed `ColumnBuf<Head>` inline — zero boxing!
    zenum Columns: <S: TVec::AsTrait<ColSpec::AsType>> -> Type {
        Empty => Columns::AsTrait<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::AsTrait,
            Tail: TVec::AsTrait<ColSpec::AsType>,
            Rest: Columns::AsTrait<S = Tail>,
        > {
            col: ColumnView::Data<ColumnBuf<Head>>,
            rest: Rest,
        } => Columns::AsTrait<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }
}
```

### Why This Beats `Vec<Box<dyn ...>>`
- **Zero per-column heap boxing** and **zero runtime downcasting** (`Any::downcast_ref`).
- **Exact Rust slice types on lookup**: borrowing column 1 returns `&[Option<f32>]`, not `&dyn Any`.
- **Heterogeneous iteration still works for free**: because each `col` is wrapped in `ColumnView::Data<...>`, every column coerces to `&dyn ColumnView::AsDynTrait` whenever you want to format or summarize all columns uniformly!

---

## Pattern 5 — Static Zero-Cost Lenses (`zstruct` + Inductively Computed `zfn`)

To project one statically typed slot out of a stateful `zenum` (`Columns<S>`) by a bounded `TFin` index — with **zero runtime index loop** and **zero `Option` fallback**:

```rust,compiles
du_t3::program! {
    /// Static lens focusing on one column of schema `S`.
    zstruct ColLens<S: TVec::AsTrait<ColSpec::AsType>> {
        type Spec: ColSpec::AsTrait + 'static;
        type Columns: crate::storage::Columns::AsTrait<S = S>;
        fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
    }
}

/// Witness for column 0: borrows `&cols.col` directly.
pub struct HeadLens<Head, Tail, TailOps>(core::marker::PhantomData<(Head, Tail, TailOps)>);

/// Witness for column k + 1: recurses into `&cols.rest` at compile time.
pub struct TailLens<Head, Tail, Inner>(core::marker::PhantomData<(Head, Tail, Inner)>);
```

`Focus::Call<S, Ix>` chooses `HeadLens` on `TFin::FZero` and `TailLens<..., Focus::Call<Tail, Prev>>` on `TFin::FSucc`, discharging `TVec::VNil => !` as impossible. At runtime, `table.column::<TFin::lit!(2 below 4)>()` compiles straight to `&self.cols.rest.rest.col.as_inner().as_slice()` (`&[String]`).

---

## Pattern 6 — Zero Plain Rust Traits via `zstruct` + `AsDynTrait`

Across both `examples/tensor` and `examples/registry`, there is **not a single hand-written plain Rust `trait`**:
- **Reification carriers** (`USize`, `RuntimeVec`, `RuntimeLayout`) are `zstruct`s constructed inline inside `zfn`s (`USize::AsTrait { const SIZE: usize = 1 + Prev::SIZE; }`).
- **Recursive runtime builders** (`SchemaOps` + `BuildSchemaOps`) are `zstruct`s whose base case is an inline struct literal and whose recursive step returns `SchemaOps::Data<..., ConsSchemaOps<...>>`.
- **Object-safe runtime views** (`BufferStorage`, `ColumnView`) are `zstruct`s whose `AsDynTrait` is generated automatically by `du_t3::program!`.

Keeping every interface inside `du_t3::program!` means `zfn`s, `TVec`s, inline literals, and `&dyn Dom::AsDynTrait` compose without glue traits.

---

## Dive Into the Full Flagship Showcases

- **[Showcase: Zero-Overhead Strided Tensors (`examples/tensor`)](example-tensor.md)** — full 7-module walkthrough of `Size`, `DimIdx`/`Coord`, `TensorLayout`, `SafeIndex` spans, quarantined 1D `Buffer`, pointer-sized `Tensor`, and safe strided `ops`.
- **[Showcase: Statically Typed Columnar Table (`examples/registry`)](example-registry.md)** — full 7-module `#![forbid(unsafe_code)]` walkthrough of `ColKind`/`WrapType`, `ColSpec`/`RowWidth`/`Select`, stateful `Row`/`Columns` + `row![]`, `SchemaOps`, static `ColLens`, and `TableRegistry`.

*(The workspace also includes `examples/protocol` and `examples/bytecode`, which are slated for an upcoming multi-file showcase refresh.)*
