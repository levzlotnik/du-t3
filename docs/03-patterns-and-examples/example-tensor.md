# Showcase: Zero-Overhead Strided Tensors (`examples/tensor`)

[`examples/tensor`](https://github.com/levzlotnik/du-t3/tree/main/examples/tensor) demonstrates how `du-t3` wraps a raw, pointer-sized C-style heap allocation (`NonNull<f32>`, **8 bytes** on 64-bit targets) in compile-time layout and index algebra — giving you O(1) strided views (**transpose**, **broadcast**, **axis-0 slice**) and full numeric kernels (**`to_contiguous`**, **`add`**, **`matmul`**) with:

- **Zero stored dimensions or strides at runtime** (`size_of::<ContiguousTensor<...>>() == size_of::<*mut f32>()`).
- **Zero runtime bounds, length, or shape checks** (no code under `src/` performs one).
- **Zero plain Rust `trait`s** (every abstraction is a `zenum` or `zstruct`).
- **All `unsafe` quarantined to a single file (`src/buffer.rs`)** that knows nothing about shapes, layouts, or strides.

---

## 1. Acyclic 7-Module Architecture

```mermaid
flowchart TD
    size["<code>size.rs</code><br/><code>Size</code> (>= 1) · <code>Size::Le</code> / <code>SubLe</code> · <code>USize</code>"]
    index["<code>index.rs</code><br/><code>DimIdx&lt;S&gt;</code> · <code>Coord&lt;N, Shape&gt;</code> · <code>safe_idx!</code>"]
    layout["<code>layout.rs</code><br/><code>TensorLayout</code> · <code>Transpose</code> · <code>BroadcastPrepend</code> · <code>SliceAxis0</code><br/><code>Cosize</code> · <code>CoordToFlatIdx</code> · <code>RuntimeLayout</code>"]
    span["<code>span.rs</code> (friends module)<br/>unforgeable <code>SafeIndex&lt;N&gt;</code> · <code>Span</code> · <code>LayoutSpan</code> · <code>DimSpan</code> · <code>AxisSpan</code>"]
    buffer["<code>buffer.rs</code> (ONLY <code>unsafe</code> module)<br/>1D <code>Buffer&lt;N, T&gt;</code> · <code>BufferRef&lt;'a, N, T&gt;</code> · <code>BufferStorage</code> + <code>AsDynTrait</code>"]
    tensor["<code>tensor.rs</code> (100% safe)<br/>pointer-sized <code>Tensor&lt;NDims, L, BufLen, B&gt;</code>"]
    ops["<code>ops.rs</code> (100% safe)<br/><code>to_contiguous</code> · <code>add</code> · <code>matmul</code>"]

    size --> index
    index --> layout
    layout --> span
    span --> buffer
    buffer --> tensor
    span --> tensor
    tensor --> ops
```

---

## 2. Positive Dimensions & Pure-`zstruct` Reification (`src/size.rs`)

Standard `TNat` includes `Zero`, which would force every buffer allocator and shape check to worry about zero-sized axes. `size.rs` defines a strictly positive Peano type `Size` (`>= 1`) and projects both `TNat` and `Size` into runtime `usize` via `zstruct USize` — with zero plain Rust traits:

```rust,compiles
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Strictly positive Peano natural numbers (`>= 1`).
    zenum Size {
        One,
        Succ<S: Size::Value>,
    }

    /// Compile-time `usize` carrier projecting DTT lengths directly into runtime constants.
    zstruct USize {
        const SIZE: usize;
    }

    /// Converts any `N: TNat` (`>= 0`) into a `USize` carrier.
    zfn NatToUSize<N: TNat::Value>: USize::Value {
        use TNat::intro::*;
        match N {
            Zero => USize::Value { const SIZE: usize = 0; },
            Succ<K: TNat::Value> => {
                let Prev: USize::Value = NatToUSize<K>;
                USize::Value {
                    const SIZE: usize = 1 + <Prev as USize::Value>::SIZE;
                }
            },
        }
    }

    impl zenum Size {
        /// Converts `Self` (`>= 1`) into a `USize` carrier.
        zfn ToUSize<Self>: USize::Value {
            use Size::intro::*;
            match Self {
                One => USize::Value { const SIZE: usize = 1; },
                Succ<S: Size::Value> => {
                    let Prev: USize::Value = ToUSize<S>;
                    USize::Value {
                        const SIZE: usize = 1 + <Prev as USize::Value>::SIZE;
                    }
                },
            }
        }
    }
}
```

Note the new-syntax recursion idiom: the `let Prev: USize::Value = NatToUSize<K>;` binding in the `Succ` arm is the *inductive hypothesis* — it normalizes one step ahead and is read back as `<Prev as USize::Value>::SIZE` inside the inline struct literal.

`size.rs` also attaches `$crate`-relative `Size::lit!(1..=24)` (rejecting `Size::lit!(0)` at macro expansion time via `compile_error!`), plus `Size::Add`, `Size::Mul`, `Size::Compare`, `Size::EqSize`, `Size::Le`, and the saturating `Size::SubLe` that powers the out-of-bounds rejection in §4.

---

## 3. Bounded Indices & Multi-Dimensional Coordinates (`src/index.rs`)

`index.rs` builds two GADTs on top of `Size`:
1. **`DimIdx: <S: Size::Value> -> Type`** — a 0-based index strictly below `S` (`IZero<S>`, `ISucc<K, I>`), with `$crate`-relative `DimIdx::lit!(i below s)` and the crate-root `safe_idx!(i below s)` literal macro.
2. **`Coord: <N: TNat::Value, Shape: TVec::Value<Size::AsType>> -> Type`** — a multi-dimensional coordinate whose rank `N` and per-axis bounds match `Shape` axis-for-axis, with `Coord::lit![]` / `Coord::lit![0 below 2, 1 below 3]` literals.

```rust,compiles
du_t3::program! {
    use zfn crate::size::{NatSuccToSize, NatToUSize};

    /// A 0-based index strictly below a positive dimension `S: Size` (`0 .. S`).
    zenum DimIdx: <S: Size::Value> -> Type {
        IZero<S: Size::Value> => DimIdx::Value<S = S>,
        ISucc<K: Size::Value, I: DimIdx::Value<S = K>>
            => DimIdx::Value<S = Size::Succ<K>>,
    }

    /// Constructively builds a `DimIdx<S = NatSuccToSize<Off + Slack>>` at value `Off`.
    /// Used by `CoordToFlatIdx` to turn any in-bounds flat offset into a genuine `DimIdx<S = BufLen>`!
    zfn FromOffsetAndSlack<Off: TNat::Value, Slack: TNat::Value>:
        DimIdx::Value<S = NatSuccToSize<TNat::Add<Off, Slack>>>
    {
        use TNat::intro::*;
        match Off {
            Zero => DimIdx::IZero<NatSuccToSize<Slack>>,
            Succ<K: TNat::Value> => DimIdx::ISucc<
                NatSuccToSize<TNat::Add<K, Slack>>,
                FromOffsetAndSlack<K, Slack>,
            >,
        }
    }
}
```

That constructive `FromOffsetAndSlack` function is a classic DTT gem: given any flat offset $f$ and slack $s = \text{BufLen} - 1 - f \ge 0$, it synthesizes a real `DimIdx` of bound `BufLen` — no casts, no runtime checks! It recurses strictly on `Off`, so Size-Change Termination is immediate, and the bound is a by-product of the value rather than a separately checked constraint.

---

## 4. Strided Layout Algebra & O(1) View Transforms (`src/layout.rs`)

Every tensor's memory mapping is captured in one `zstruct`:

```rust,compiles
du_t3::program! {
    use zfn TVec::{Tail as _, Reverse as _};
    use zfn Size::{Pred as _, Mul as _, ToNat as _, ToUSize as _, SubLe as _};
    use zfn DimIdx::ToNat as _;
    use zfn crate::size::{NatSuccToSize, NatToUSize};

    /// A compile-time strided layout for a rank-`NDims` tensor:
    /// `flat_offset(c) = Offset + Σ c_i * Strides_i`.
    zstruct TensorLayout<NDims: TNat::Value> {
        type Shape: TVec::Value<Size::AsType, N = NDims>;
        type Strides: TVec::Value<TNat::AsType, N = NDims>;
        type Offset: TNat::Value;
    }

    /// Standard C-order (row-major) strides: `[2, 3, 4] -> [12, 4, 1]`.
    zfn RowMajorStrides<S: TVec::Value<Size::AsType>>:
        TVec::Value<TNat::AsType, N = S::N>
    {
        use TVec::intro::*;
        match S as TVec::Value<Size::AsType, N: TNat::Value = S::N> {
            VNil<Size::AsType> => VNil<TNat::AsType>,
            VCons<Size::AsType, Head: Size::Value, Tail: TVec::Value<Size::AsType>> => {
                let TailNumel: Size::Value = ShapeNumel<Tail>;
                let HeadStride: TNat::Value = Size::ToNat<TailNumel>;
                let TailStrides: TVec::Value<TNat::AsType, N = Tail::N> = RowMajorStrides<Tail>;
                VCons<TNat::AsType, HeadStride, TailStrides>
            },
        }
    }
}
```

The canonical zero-offset contiguous layout is a **type alias over the inline-literal carrier** — `Contiguous<S>` is `TensorLayout::Data<N, ContiguousCarrier<S, RowMajorStrides<S>>>`, where the hand-written `ContiguousCarrier` witness implements `TensorLayout::Interface<N>` for any `N` definitionally equal to `S`'s length:

```rust,compiles
/// Witness carrier for `Contiguous` implementing `TensorLayout::Interface<N>`.
pub struct ContiguousCarrier<S, Strides>(core::marker::PhantomData<fn() -> (S, Strides)>);

impl<N, S, Strides> TensorLayout::Interface<N> for ContiguousCarrier<S, Strides>
where
    N: TNat::Value,
    S: TVec::Term<Size::AsType, N: IsDefEq<N>>,
    Strides: TVec::Term<TNat::AsType, N: IsDefEq<N>>,
{
    type Shape = S;
    type Strides = Strides;
    type Offset = TNat::Zero;
}

/// Canonical zero-offset row-major contiguous layout for shape `S`.
pub type Contiguous<S> = TensorLayout::Data<
    <S as TVec::Intro<Size::AsType>>::N,
    ContiguousCarrier<S, RowMajorStrides<S>>,
>;
```

### Zero-Copy Layout Transforms (Computed Purely at Compile Time)

The transforms are `zfn`s attached to `impl<NDims: TNat::Value> zstruct TensorLayout<NDims>` (`Transpose<Self>`, `BroadcastPrepend<Self, D>`), plus the free `SliceAxis0<K, L, Idx>`:

| Transform | Effect on `Shape` | Effect on `Strides` | Effect on `Offset` | Runtime Cost |
|---|---|---|---|---|
| **`TensorLayout::Transpose<NDims, L>`** | Reverses `Shape` | Reverses `Strides` | Unchanged | **0 instructions** |
| **`TensorLayout::BroadcastPrepend<NDims, L, D>`** | Prepends `D` (`NDims + 1`) | Prepends stride **`0`** | Unchanged | **0 instructions** |
| **`SliceAxis0<K, L, Idx>`** | Drops axis 0 (`TVec::Tail`) | Drops stride 0 | `Offset + DimIdx::ToNat<Idx> * stride_0` | **0 instructions** |

### Soundness Side Condition: `Cosize(L) <= BufLen`

`layout.rs` computes:
- **`MaxSpan<Shape, Strides>`** = $\sum_i (\text{shape}_i - 1) \cdot \text{stride}_i$ (maximum relative offset reachable by any in-bounds coordinate).
- **`TensorLayout::Cosize<NDims, L>`** = `NatSuccToSize<Offset + MaxSpan>` = $1 + \text{Offset} + \text{MaxSpan}$ (minimum storage capacity required to safely address every coordinate of `L`).
- **`Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>`** — the single `rustc`-checked obligation gating every span iterator and kernel!
- **`LayoutToRuntime<NDims, L>`** — projects `Shape`, `Strides`, and `Offset` into a `zstruct RuntimeLayout` (`fn shape() -> Vec<usize>`, `fn strides() -> Vec<usize>`, `fn offset() -> usize`) via the `SizeVecToRuntime` / `NatVecToRuntime` / `NatToUSize` projections, so runtime span iterators can step over strided memory.

The out-of-bounds defense is the type alias **`CoordToFlatIdx<NDims, L, BufLen, C>`**: `DimIdx::FromOffsetAndSlack<CoordToFlat<...>, Size::SubLe<BufLen, NatSuccToSize<CoordToFlat<...>>>>`. Since `SubLe` saturates to `0` the moment the offset passes `BufLen`, an out-of-bounds coordinate normalizes to a *larger* bound and simply fails to satisfy `DimIdx::Value<S: IsDefEq<BufLen>>` — a type error instead of a panic.

---

## 5. Friends Module (`src/span.rs`) & Quarantined 1D Storage (`src/buffer.rs`)

### `span.rs`: The Unforgeable `SafeIndex<N>` Capability

`SafeIndex<N>` stores one private `usize` and has **no public or `pub(crate)` constructors**:

```rust,compiles
pub struct SafeIndex<N: Size::Value> {
    raw: usize,
    _cap: PhantomData<N>,
}
```

Trying to construct one manually fails with `E0451` (fields `raw` and `_cap` are private) — the `compile_fail` doctest in `span.rs` proves it:

```rust,does_not_compile
use du_t3_example_tensor::size::Size;
use du_t3_example_tensor::span::SafeIndex;

let forged = SafeIndex::<Size::lit!(6)> { raw: 0, _cap: core::marker::PhantomData };
```

Only `span.rs` can mint `SafeIndex<N>`:
- From a compile-time `DimIdx<S = N>` (`SafeIndex::from_dim_idx::<I>()` or `safe_idx!(2 below 6)`), OR
- From verified span iterators — `Span<Start, End, BufLen>` (requires `DimIdx::InOrder<Start, End, BufLen>: IsDefEq<TBool::True>`), `LayoutSpan<NDims, L, BufLen>`, `DimSpan<D>`, and `AxisSpan<BufLen>` / `SafeAxisIdx<D>` (all requiring `Size::Le<TensorLayout::Cosize<NDims, L>, BufLen>: IsDefEq<TBool::True>`).

### `buffer.rs`: The Only `unsafe` File in the Crate

`buffer.rs` is strictly 1D and knows **nothing** about tensor layouts or dimensions:
- **`zstruct BufferStorage<N: Size::Value>`**: defines `as_ptr`, `as_slice`, `get_idx(&self, idx: SafeIndex<N>) -> &f32`, `as_ref_storage(&self) -> BufferRef<'_, N, f32>`, plus defaulted `len()` and `sum()`. Every method is dyn-compatible, so `du_t3::program!` automatically emits **`BufferStorage::AsDynTrait<N>`**.
- **`Buffer<N, T>`** (`#[repr(transparent)]`, single `NonNull<T>`, panic-safe `InitGuard`/`DeallocGuard` on drop) and **`BufferRef<'a, N, T>`** (borrowed pointer-sized witness).
- **`Index<SafeIndex<N>>` / `IndexMut<SafeIndex<N>>`**: performs the **single unchecked pointer addition** `unsafe { &*self.ptr.as_ptr().add(idx.as_usize()) }`, sound by `SafeIndex<N>`'s unforgeable invariant.

---

## 6. Unified Pointer-Sized `Tensor` & Safe Kernels (`src/tensor.rs`, `src/ops.rs`)

`Tensor<NDims, L, BufLen, B = Buffer<BufLen, f32>>` is `#[repr(transparent)]` over `BufferStorage::Data<BufLen, B>`:
- **Owned** (`ContiguousTensor<Shape>` / `Tensor<NDims, L, BufLen>`) and **borrowed** (`BorrowedTensor<'a, NDims, L, BufLen>`, via `as_borrowed()` or any view transform) share **one unified type and method set**, both measuring **`8 bytes`**.
- `tensor.get::<C>()` is literally `&self[self.index_of::<C>()]` (via `CoordToFlatIdx`), with `C: Coord::Value<N: IsDefEq<NDims>, Shape: IsDefEq<TensorLayout::Shape<NDims, L>>>`.
- `tensor.as_dyn()` returns `&dyn BufferStorage::AsDynTrait<BufLen>`, erasing owned vs. borrowed storage behind one object-safe view; `PartialEq` compares *logical* elements through `layout_span()`, never raw storage.
- Owned tensors additionally get `filled` / `zeros` / `from_fn` / `from_vec` / `from_slice` (the last two validate `len == BufLen` at the runtime boundary and return `Result<Self, String>`), `get_mut`, `into_transposed`, and `reshape::<NewNDims, NewShape>()` (statically requires `IsContiguous<L> == True`, `Numel<L> == ShapeNumel<NewShape>`, and `ShapeNumel<NewShape> <= BufLen`).
- Every kernel in `src/ops.rs` (`to_contiguous`, `add`, `matmul`) is **100% safe Rust** looping over `LayoutSpan` / `AxisSpan` / `DimSpan`:

```rust,compiles
// Inside `examples/tensor/src/ops.rs` — 100% safe Rust, zero bounds checks!
let mut out = ContiguousTensor::<TensorLayout::Shape<NDims, L>>::zeros();
for (dst, src) in out.layout_span().zip(tensor.layout_span()) {
    out[dst] = tensor[src];
}
```

### End-to-End Usage Example

This is the verbatim `lib.rs` quickstart doctest (run by `cargo test -p du-t3-example-tensor`):

```rust,compiles
use core::mem::size_of;
use du_t3::std::TNat;
use du_t3_example_tensor::{
    add, matmul, safe_idx, BorrowedTensor, Buffer, BufferStorage, Contiguous, ContiguousTensor,
    Coord, DimIdx, DimSpan, Shape1, Shape2, Size, Span, TensorLayout,
};

type Two = Size::lit!(2);
type Three = Size::lit!(3);
type Six = Size::lit!(6);

let buf = Buffer::<Six, f32>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
assert_eq!(buf[safe_idx!(2 below 6)], 3.0);
assert_eq!(buf.get::<DimIdx::lit!(5 below 6)>(), &6.0);

let tail = Span::<DimIdx::lit!(3 below 6), DimIdx::lit!(5 below 6), Six>::new();
assert_eq!(tail.map(|idx| buf[idx]).collect::<Vec<_>>(), vec![4.0, 5.0, 6.0]);
assert_eq!(DimSpan::<Two>::new().count(), 2);

type L23 = Contiguous<Shape2<Two, Three>>;
type L23T = TensorLayout::Transpose<TNat::lit!(2), L23>;

let a = ContiguousTensor::<Shape2<Two, Three>>::from_vec(vec![
    1.0, 2.0, 3.0,
    4.0, 5.0, 6.0,
]).unwrap();
assert_eq!(
    size_of::<ContiguousTensor<Shape2<Two, Three>>>(),
    size_of::<*mut f32>(),
);
assert_eq!(*a.get::<Coord::lit![1 below 2, 2 below 3]>(), 6.0);
assert_eq!(a[a.index_of::<Coord::lit![0 below 2, 1 below 3]>()], 2.0);

fn storage_at<N: Size::Value>(
    storage: &dyn BufferStorage::AsDynTrait<N>,
    idx: du_t3_example_tensor::SafeIndex<N>,
) -> f32 {
    *storage.get_idx(idx)
}
assert_eq!(storage_at(a.as_dyn(), safe_idx!(4 below 6)), 5.0);

let tr: BorrowedTensor<'_, TNat::lit!(2), L23T, Six> = a.transpose();
assert_eq!(size_of_val(&tr), size_of::<*mut f32>());
assert!(core::ptr::eq(a.as_ptr(), tr.as_ptr()));
assert_eq!(*tr.get::<Coord::lit![2 below 3, 1 below 2]>(), 6.0);

let row1 = a.slice_axis0::<DimIdx::lit!(1 below 2)>();
assert_eq!(*row1.get::<Coord::lit![0 below 3]>(), 4.0);

let bias = ContiguousTensor::<Shape1<Three>>::from_slice(&[10.0, 20.0, 30.0]).unwrap();
let shifted = add(&a, &bias.broadcast_prepend::<Two>());
assert_eq!(shifted.as_slice(), &[11.0, 22.0, 33.0, 14.0, 25.0, 36.0]);

let prod = matmul(&a, &a.transpose());
assert_eq!(prod.as_slice(), &[14.0, 32.0, 32.0, 77.0]);
```

### Compile-Time Rejections (Verified by `compile_fail` Doctests)

```rust,does_not_compile
type Two = Size::lit!(2);
type Three = Size::lit!(3);
type Four = Size::lit!(4);
type L23 = Contiguous<Shape2<Two, Three>>;

let a = ContiguousTensor::<Shape2<Two, Three>>::zeros();

// 1. Adding tensors of incompatible shapes `[2, 3]` and `[3, 2]`
//    (`TensorLayout::Shape<NDims, LA>: IsDefEq<TensorLayout::Shape<NDims, LB>>` fails):
let b = ContiguousTensor::<Shape2<Three, Two>>::zeros();
let _ = add(&a, &b); // E0277

// 2. Matmul with mismatched inner dimensions `[2, 3]` * `[4, 2]`:
let c = ContiguousTensor::<Shape2<Four, Two>>::zeros();
let _ = matmul(&a, &c); // E0277: inner dim Three != Four

// 3. Out-of-bounds coordinates and rank mismatches (CoordToFlatIdx saturates):
let _ = a.get::<Coord::lit![2 below 2, 0 below 3]>(); // E0277
let _ = a.get::<Coord::lit![0 below 2]>();            // E0277: rank 1 != 2

// 4. Reshape that grows the element count `[2, 3]` (6) -> `[2, 4]` (8):
let _ = a.reshape::<TNat::lit!(2), Shape2<Two, Four>>(); // E0277: Numel mismatch

// 5. Storage smaller than the layout's Cosize (2 < 6 for a [2, 3] layout):
let _ = Tensor::<TNat::lit!(2), L23, Size::lit!(2)>::filled(0.0); // E0277: Size::Le fails

// 6. Zero-sized axis or out-of-bounds index literal:
type Zero = Size::lit!(0);                  // compile_error!
type BadIdx = DimIdx::lit!(2 below 2);      // compile_error!
```