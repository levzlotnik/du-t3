# Showcase: Zero-Overhead Strided Tensors (`examples/tensor`)

[`examples/tensor`](../../examples/tensor) demonstrates how `du-t3` wraps a raw, pointer-sized C-style heap allocation (`NonNull<f32>`, **8 bytes** on 64-bit targets) in compile-time layout and index algebra — giving you O(1) strided views (**transpose**, **broadcast**, **axis-0 slice**) and full numeric kernels (**`to_contiguous`**, **`add`**, **`matmul`**) with:

- **Zero stored dimensions or strides at runtime** (`size_of::<Tensor<...>>() == size_of::<*mut f32>()`).
- **Zero runtime bounds, length, or shape checks** (and zero `assert!`s anywhere under `src/`).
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
        Succ<S: Size::AsTrait>,
    }

    /// Compile-time `usize` carrier projecting DTT lengths directly into runtime constants.
    zstruct USize {
        const SIZE: usize;
    }

    /// Converts any `N: TNat` (`>= 0`) into a `USize` carrier.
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

    impl Size {
        /// Converts `Self` (`>= 1`) into a `USize` carrier.
        zfn ToUSize<Self>: USize::AsTrait {
            use Size::intro::*;
            match Self {
                One => USize::AsTrait { const SIZE: usize = 1; },
                Succ<S: Size::AsTrait> => {
                    let Prev: USize::AsTrait = ToUSize::Call<S>;
                    USize::AsTrait { const SIZE: usize = 1 + Prev::SIZE; }
                },
            }
        }
    }
}
```

`size.rs` also attaches `$crate`-relative `Size::lit!(1..=24)`, rejecting `Size::lit!(0)` at macro expansion time, plus `Size::Add`, `Size::Mul`, `Size::Le`, and `Size::SubLe`.

---

## 3. Bounded Indices & Multi-Dimensional Coordinates (`src/index.rs`)

`index.rs` builds two GADTs on top of `Size`:
1. **`DimIdx: <S: Size::AsTrait> -> Type`** — a 0-based index strictly below `S` (`IZero<S>`, `ISucc<K, I>`), with `$crate`-relative `DimIdx::lit!(i below s)` and `safe_idx!(i below s)`.
2. **`Coord: <N: TNat::AsTrait, Shape: TVec::AsTrait<Size::AsType, N = N>> -> Type`** — a multi-dimensional coordinate whose length `N` and per-axis bounds match `Shape` axis-for-axis!

```rust,compiles
du_t3::program! {
    /// A 0-based index strictly below a positive dimension `S: Size` (`0 .. S`).
    zenum DimIdx: <S: Size::AsTrait> -> Type {
        IZero<S: Size::AsTrait> => DimIdx::AsTrait<S = S>,
        ISucc<K: Size::AsTrait, I: DimIdx::AsTrait<S = K>>
            => DimIdx::AsTrait<S = Size::Succ<K>>,
    }

    /// Constructively builds a `DimIdx<S = Offset + Slack + 1>` at value `Offset`.
    /// Used by `CoordToFlatIdx` to turn any in-bounds flat offset into a genuine `DimIdx<S = BufLen>`!
    zfn FromOffsetAndSlack<Offset: TNat::AsTrait, Slack: TNat::AsTrait>:
        DimIdx::AsTrait<S = NatSuccToSize::Call<TNat::Add::Call<Offset, Slack>>>
    {
        use du_t3::std::TNat::intro::*;
        match Offset {
            Zero => DimIdx::IZero<NatSuccToSize::Call<Slack>>,
            Succ<K: TNat::AsTrait> => DimIdx::ISucc<
                NatSuccToSize::Call<TNat::Add::Call<K, Slack>>,
                FromOffsetAndSlack::Call<K, Slack>,
            >,
        }
    }
}
```

That constructive `FromOffsetAndSlack` function is a classic DTT gem: given any flat offset $f$ and slack $s = \text{BufLen} - 1 - f \ge 0$, it synthesizes a real `DimIdx` of bound `BufLen` — no casts, no runtime checks!

---

## 4. Strided Layout Algebra & O(1) View Transforms (`src/layout.rs`)

Every tensor's memory mapping is captured in one `zstruct`:

```rust,compiles
du_t3::program! {
    /// Strided layout for a rank-`NDims` tensor:
    /// `flat_offset(c) = Offset + Σ c_i * Strides_i`.
    zstruct TensorLayout<NDims: TNat::AsTrait> {
        type Shape: TVec::AsTrait<Size::AsType, N = NDims>;
        type Strides: TVec::AsTrait<TNat::AsType, N = NDims>;
        type Offset: TNat::AsTrait;
    }

    /// Standard C-order (row-major) strides: `[2, 3, 4] -> [12, 4, 1]`.
    zfn RowMajorStrides<S: TVec::AsTrait<Size::AsType>>:
        TVec::AsTrait<TNat::AsType, N = S::N>
    {
        use du_t3::std::TVec::intro::*;
        match S as TVec::AsTrait<Size::AsType, N: TNat::AsTrait = S::N> {
            VNil<Size::AsType> => VNil<TNat::AsType>,
            VCons<Size::AsType, Head: Size::AsTrait, Tail: TVec::AsTrait<Size::AsType>> =>
                VCons<
                    TNat::AsType,
                    Size::ToNat::Call<ShapeNumel::Call<Tail>>,
                    RowMajorStrides::Call<Tail>,
                >,
        }
    }

    /// Canonical zero-offset contiguous layout for shape `S`.
    zfn Contiguous<S: TVec::AsTrait<Size::AsType>>: TensorLayout::AsTrait<S::N> {
        TensorLayout::AsTrait<S::N> {
            type Shape = S;
            type Strides = RowMajorStrides::Call<S>;
            type Offset = TNat::Zero;
        }
    }
}
```

### Zero-Copy Layout Transforms (Computed Purely at Compile Time)

| Transform | Effect on `Shape` | Effect on `Strides` | Effect on `Offset` | Runtime Cost |
|---|---|---|---|---|
| **`Transpose`** | Reverses `Shape` | Reverses `Strides` | Unchanged | **0 instructions** |
| **`BroadcastPrepend<D>`** | Prepends `D` (`NDims + 1`) | Prepends stride **`0`** | Unchanged | **0 instructions** |
| **`SliceAxis0<Start, Len>`** | Replaces axis 0 with `Len` | Unchanged | `Offset + Start * Strides[0]` | **0 instructions** |

### Soundness Side Condition: `Cosize(L) <= BufLen`

`layout.rs` computes:
- **`MaxSpan<Shape, Strides>`** = $\sum_i (\text{shape}_i - 1) \cdot \text{stride}_i$ (maximum relative offset reachable by any in-bounds coordinate).
- **`TensorLayout::Cosize`** = `NatSuccToSize<Offset + MaxSpan>` (minimum storage capacity required to safely address every coordinate of `L`).
- **`Size::Le::Call<Cosize, BufLen>: IsDefEq<TBool::True>`** — the single `rustc`-checked obligation gating every span iterator and kernel!
- **`LayoutToRuntime`** — projects `Shape`, `Strides`, and `Offset` into a `zstruct RuntimeLayout` (`fn shape() -> Vec<usize>`, `fn strides() -> Vec<usize>`, `fn offset() -> usize`) so runtime span iterators can step over strided memory.

---

## 5. Friends Module (`src/span.rs`) & Quarantined 1D Storage (`src/buffer.rs`)

### `span.rs`: The Unforgeable `SafeIndex<N>` Capability

`SafeIndex<N>` stores one private `usize` and has **no public or `pub(crate)` constructors**:

```rust,compiles
pub struct SafeIndex<N: Size::AsTrait> {
    raw: usize,
    _cap: PhantomData<N>,
}
```

Trying to construct one manually fails with `E0451`:

```rust,does_not_compile
use du_t3_example_tensor::size::Size;
use du_t3_example_tensor::span::SafeIndex;

let forged = SafeIndex::<Size::lit!(6)> { raw: 0, _cap: core::marker::PhantomData };
```

Only `span.rs` can mint `SafeIndex<N>`:
- From a compile-time `DimIdx<S = N>` (`SafeIndex::from_dim_idx<I>()` or `safe_idx!(2 below 6)`), OR
- From verified span iterators (`Span`, `LayoutSpan`, `DimSpan`, `AxisSpan`) whose constructors require `Size::Le::Call<Cosize, BufLen>: IsDefEq<TBool::True>`.

### `buffer.rs`: The Only `unsafe` File in the Crate

`buffer.rs` is strictly 1D and knows **nothing** about tensor layouts or dimensions:
- **`zstruct BufferStorage<N: Size::AsTrait>`**: defines `as_ptr`, `as_slice`, `get_idx(&self, idx: SafeIndex<N>) -> &f32`, `as_ref_storage(&self) -> BufferRef<'_, N, f32>`, plus defaulted `len()` and `sum()`. Every method is dyn-compatible, so `du_t3::program!` automatically emits **`BufferStorage::AsDynTrait<N>`**.
- **`Buffer<N, T>`** (`#[repr(transparent)]`, single `NonNull<T>`, panic-safe `InitGuard`/`DeallocGuard` on drop) and **`BufferRef<'a, N, T>`** (borrowed pointer-sized witness).
- **`Index<SafeIndex<N>>` / `IndexMut<SafeIndex<N>>`**: performs the **single unchecked pointer addition** `unsafe { &*self.ptr.as_ptr().add(index.as_usize()) }`, sound by `SafeIndex<N>`'s unforgeable invariant.

---

## 6. Unified Pointer-Sized `Tensor` & Safe Kernels (`src/tensor.rs`, `src/ops.rs`)

`Tensor<NDims, L, BufLen, B = Buffer<BufLen, f32>>` is `#[repr(transparent)]` over `BufferStorage::Data<BufLen, B>`:
- **Owned** (`Tensor<NDims, L, BufLen>`) and **borrowed** (`BorrowedTensor<'a, NDims, L, BufLen>`) share **one unified type and method set**, both measuring **`8 bytes`**.
- `tensor.get::<C>()` is literally `&self[self.index_of::<C>()]` (via `CoordToFlatIdx`).
- `tensor.as_dyn()` returns `&dyn BufferStorage::AsDynTrait<BufLen>`, erasing owned vs. borrowed storage behind one object-safe trait.
- Every kernel in `src/ops.rs` (`to_contiguous`, `add`, `matmul`) is **100% safe Rust** looping over `LayoutSpan` / `AxisSpan` / `DimSpan`:

```rust,compiles
// Inside `examples/tensor/src/ops.rs` — 100% safe Rust, zero bounds checks!
let mut out = ContiguousTensor::<TensorLayout::Shape<NDims, L>>::zeros();
for (dst, src) in out.layout_span().zip(tensor.layout_span()) {
    out[dst] = tensor[src];
}
```

### End-to-End Usage Example

```rust,compiles
use core::mem::size_of;
use du_t3_example_tensor::{
    add, matmul, to_contiguous, ContiguousTensor, DimIdx, Shape2, Size,
};

type Two = Size::lit!(2);
type Three = Size::lit!(3);

// 1. Allocate a pointer-sized 2x3 tensor (8 bytes at runtime!)
let a = ContiguousTensor::<Shape2<Two, Three>>::from_array([
    1.0, 2.0, 3.0,
    4.0, 5.0, 6.0,
]);
assert_eq!(size_of_val(&a), size_of::<*mut f32>());

// 2. O(1) zero-copy transpose view (3x2, still 8 bytes, shares `a`'s buffer!)
let a_t = a.as_ref().transpose();

// 3. Matrix multiplication directly over the transposed view: [2, 3] * [3, 2] -> [2, 2]
let gram = matmul(&a, &a_t);
assert_eq!(gram.as_slice(), &[14.0, 32.0, 32.0, 77.0]);

// 4. Broadcast a [3] row vector into [2, 3] with stride 0, and add to `a` without copying!
let bias = ContiguousTensor::<du_t3::std::TVec::lit![Size::AsType; Three]>::from_array([10.0, 20.0, 30.0]);
let bias_2x3 = bias.as_ref().broadcast_prepend::<Two>();
let shifted = add(&a, &bias_2x3);
assert_eq!(shifted.as_slice(), &[11.0, 22.0, 33.0, 14.0, 25.0, 36.0]);

// 5. Slice row 1 out of `shifted` (offset advances by 3 at compile time) and materialize:
let row1 = shifted.as_ref().slice_axis0::<DimIdx::lit!(1 below 2), Size::lit!(1)>();
assert_eq!(to_contiguous(&row1).as_slice(), &[14.0, 25.0, 36.0]);

// 6. Erase owned/borrowed storage behind `&dyn BufferStorage::AsDynTrait<Size::lit!(6)>`:
let erased = a.as_dyn();
assert_eq!(erased.len(), 6);
assert_eq!(erased.sum(), 21.0);
```

### Compile-Time Rejections (Verified by `compile_fail` Doctests)

```rust,does_not_compile
// 1. Adding tensors of incompatible shapes `[2, 3]` and `[3, 2]`:
let a = ContiguousTensor::<Shape2<Two, Three>>::zeros();
let b = ContiguousTensor::<Shape2<Three, Two>>::zeros();
let _ = add(&a, &b); // E0271: Shape [2, 3] != Shape [3, 2]

// 2. Matmul with mismatched inner dimensions `[2, 3]` * `[2, 3]`:
let _ = matmul(&a, &a); // E0271 / E0308: inner dim Three != Two

// 3. Zero-sized axis or out-of-bounds slice index:
type Zero = Size::lit!(0);                  // compile_error!
type BadIdx = DimIdx::lit!(2 below 2);      // compile_error!
```
