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
        Succ<S: Size::Value>,
    }

    /// Bounded 0-based index strictly below `S` (`0 .. S`): out-of-bounds indices cannot exist!
    zenum DimIdx: <S: Size::Value> -> Type {
        IZero<S: Size::Value> => DimIdx::Value<S = S>,
        ISucc<K: Size::Value, I: DimIdx::Value<S = K>>
            => DimIdx::Value<S = Size::Succ<K>>,
    }
}
```

### Why This Beats Runtime Validation
- **Allocation without positivity checks**: `alloc_raw<N: Size::Value, T>()` in `examples/tensor/src/buffer.rs` never has to guard against `len == 0` because `Size` has no `Zero` constructor.
- **Indexing without bounds checks**: `Buffer::get<I>(&self) -> &T` requires `I: DimIdx::Value<S: IsDefEq<N>>` (or `I: DimIdx::Value<S := N>` inside `du_t3::program!`) — the index's bound must be *definitionally* the buffer's capacity `N`, which `rustc`'s solver discharges for every `DimIdx::lit!(i below n)` with `i < n`.
- **Impossible arms become `=> !`**: whenever a function accepts a non-empty schema `S: TVec::Value<ColSpec::AsType, N = TNat::Succ<K>>`, the `VNil<ColSpec::AsType>` arm is written `VNil<ColSpec::AsType> => !` — no `unreachable!()` and no dummy default value.

```rust,does_not_compile
// Neither of these can even be named — both are rejected at macro-expansion time:
type ZeroAxis    = Size::lit!(0);              // compile_error!: "tensor dimension Size must be >= 1"
type OutOfBounds = DimIdx::lit!(3 below 3);    // compile_error!: "DimIdx index out of bounds (must satisfy i < s)"
```

---

## Pattern 2 — Capability / "Friends" Modules to Quarantine `unsafe`

When you want C-level zero-bounds-check raw-pointer speed **without** sprinkling `unsafe` across every algorithm:

```mermaid
flowchart LR
    span["<code>span.rs</code> (friends module)<br/>private <code>SafeIndex&lt;N&gt;</code> field<br/>only minted by <code>du-t3</code>-checked paths"]
    buf["<code>buffer.rs</code> (ONLY <code>unsafe</code>)<br/>1D <code>Buffer&lt;N, T&gt;</code><br/><code>Index&lt;SafeIndex&lt;N&gt;&gt;</code>"]
    ops["<code>tensor.rs</code> + <code>ops.rs</code> (100% SAFE)<br/><code>for (dst, src) in out.layout_span().zip(tensor.layout_span()) { out[dst] = tensor[src]; }</code>"]

    span -- "unforgeable capability" --> buf
    span -- "yields SafeIndex" --> ops
    buf -- "safe Index impl" --> ops
```

1. **Private capability struct** (`span.rs`): `SafeIndex<N>` stores a private `raw: usize` with **zero public or `pub(crate)` constructors** — the struct-literal doctest in `span.rs` is `compile_fail`. Only `SafeIndex::from_dim_idx<I>()` and span iterators gated by `Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>` can mint one:
   ```rust,compiles
   pub struct SafeIndex<N: Size::Value> {
       raw: usize,
       _cap: PhantomData<N>,
   }

   impl<N: Size::Value> SafeIndex<N> {
       pub fn from_dim_idx<I>() -> Self
       where
           I: DimIdx::Expr<__NF: DimIdx::Value<S: IsDefEq<N>>>,
           DimIdx::ToUSize<I>: USize::Expr,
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

    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::Value>: NullableType::Value {
        match Nullable {
            TBool::True => NullableType::Value {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(value) => value.to_string(),
                        None => String::from("NULL"),
                    }
                }
            },
            TBool::False => NullableType::Value {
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

Then `ColKind::Repr<Self, Nullable>` needs only 4 arms (one per `ColKind`), each binding `let NullTy: NullableType::Value = WrapType<i64, Nullable>;` directly in the arm body (no compute-block braces needed for a single `let`)! Every downstream buffer (`ColumnBuf<C>`), row (`Row`), and lens (`ColLens`) uses the resolved `CellTy` and **never branches on nullability again**.

---

## Pattern 4 — Stateful Schema-Indexed `zenum`s Instead of `Vec<Box<dyn ...>>`

When the number and types of runtime slots are known from a type-level schema `S: TVec::Value<ColSpec::AsType>`, store them directly in a **stateful `zenum`**:

```rust,compiles
du_t3::program! {
    /// Each `Cons` carries one strongly-typed column buffer inline — zero boxing!
    zenum Columns: <S: TVec::Value<ColSpec::AsType>> -> Type {
        Empty => Columns::Value<S = TVec::VNil<ColSpec::AsType>>,
        Cons<
            Head: ColSpec::Value,
            Tail: TVec::Value<ColSpec::AsType>,
            Buf: ColumnView::Interface,
            Rest: Columns::Value<S = Tail>,
        > {
            col: ColumnView::Data<Buf>,
            rest: Rest,
        } => Columns::Value<S = TVec::VCons<ColSpec::AsType, Head, Tail>>,
    }
}
```

### Why This Beats `Vec<Box<dyn ...>>`
- **Zero per-column heap boxing** and **zero runtime downcasting** (`Any::downcast_ref`).
- **Exact Rust slice types on lookup**: borrowing column 1 returns `&[Option<f32>]`, not `&dyn Any`.
- **Heterogeneous iteration still works for free**: because each `col` is wrapped in `ColumnView::Data<...>`, every column coerces to `&dyn ColumnView::AsDynTrait` whenever you want to format or summarize all columns uniformly — `SchemaOps::visit_views` does exactly that with `FnMut(&dyn ColumnView::AsDynTrait)`.

---

## Pattern 5 — Static Zero-Cost Lenses (`zstruct` + Inductively Computed `zfn`)

To project one statically typed slot out of a stateful `zenum` (`Columns<S>`) by a bounded `TFin` index — with **zero runtime index loop** and **zero `Option` fallback**:

```rust,compiles
du_t3::program! {
    /// Static lens focusing on one column of schema `S`.
    zstruct ColLens<S: TVec::Value<ColSpec::AsType>> {
        type Spec: ColSpec::Value + 'static;
        type Columns: crate::storage::Columns::Value<S = S>;
        fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
    }
}

/// Witness for column 0: borrows `&cols.col` directly.
pub struct HeadLens<Head, Tail, TailOps>(core::marker::PhantomData<(Head, Tail, TailOps)>);

/// Witness for column k + 1: recurses into `&cols.rest` at compile time.
pub struct TailLens<Head, Tail, Inner>(core::marker::PhantomData<(Head, Tail, Inner)>);
```

`Focus<S, Ix>` matches on `Ix as TFin::Value<N: TNat::Value = Ix::N>`, choosing `FocusHead<K, S>` on `FZero<K>` and `FocusStep<Prev::N, Prev, S>` on `FSucc<Prev>`; both heads discharge the `VNil<ColSpec::AsType> => !` arm as impossible, and `FocusStep` returns the inline lens carrier `ColLens::Data<TVec::VCons<ColSpec::AsType, Head, Tail>, TailLens<Head, Tail, Focus<Tail, Prev>>>`. At runtime, `table.column::<TFin::lit!(1 below 4)>()` compiles straight to `<TailLens<Head, Tail, HeadLens<...>>>::get(&self.cols)` = `&self.cols.rest.col` (`&[Option<f32>]`, exactly the `scores` column of the `table.rs` doctest).

---

## Pattern 6 — Zero Plain Rust Traits via `zstruct` + `AsDynTrait`

Across both `examples/tensor` and `examples/registry`, there is **not a single hand-written plain Rust `trait`**:
- **Reification carriers** (`USize`) are `zstruct`s constructed inline inside `zfn`s (`USize::Value { const SIZE: usize = 1 + <Prev as USize::Value>::SIZE; }`), with the runtime value read back as `<Size::ToUSize<N> as USize::Expr>::SIZE` in plain Rust (or `<Size::ToUSize<N> as USize::Value>::SIZE` inside `du_t3::program!`).
- **Recursive runtime builders** (`SchemaOps` + `BuildSchemaOps`) are `zstruct`s whose base case is an inline `SchemaOps::Value<TVec::VNil<ColSpec::AsType>> { ... }` literal and whose recursive step returns `SchemaOps::Value<...>` for the `VCons` tail via the `SchemaOps::Interface<TVec::VCons<...>> for ConsSchemaOps<...>` witness.
- **Object-safe runtime views** (`ColumnView`, `BufferStorage`) are `zstruct`s whose `AsDynTrait` is generated automatically by `du_t3::program!`.

Keeping every interface inside `du_t3::program!` means `zfn`s, `TVec`s, inline literals, and `&dyn ColumnView::AsDynTrait` compose without glue traits.

---

## Dive Into the Full Flagship Showcases

- **[Showcase: Zero-Overhead Strided Tensors (`examples/tensor`)](example-tensor.md)** — full 7-module walkthrough of `Size`, `DimIdx`/`Coord`, `TensorLayout`, `SafeIndex` spans, quarantined 1D `Buffer`, pointer-sized `Tensor`, and safe strided `ops`.
- **[Showcase: Statically Typed Columnar Table (`examples/registry`)](example-registry.md)** — full 6-module `#![forbid(unsafe_code)]` walkthrough of `ColKind`/`WrapType`, `ColSpec`/`RowWidth`/`Select`, stateful `Row`/`Columns` + `row![]`, `SchemaOps`, static `ColLens`, and `TableRegistry`.

*(The workspace also includes `examples/protocol` and `examples/bytecode` — both now ported single-file showcases exercising `decl zfn` Pi attachments, `below` course-of-values recursion, and the full `[dtt]` diagnostic surface.)*