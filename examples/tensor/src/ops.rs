//! Strided runtime kernels operating on any [`Tensor`] (contiguous,
//! transposed, sliced, or broadcast) by walking the [`crate::span`] iterators of
//! each view.
//!
//! Every kernel carries `Size::Le::Call<Cosize, BufLen>: IsDefEq<TBool::True>`
//! in its `where` clause, so `Cosize(L) <= BufLen` — the side condition that
//! makes every yielded offset addressable — is discharged by `rustc`'s trait
//! solver instead of at runtime. Kernels are plain `safe` Rust: they index
//! tensors with the [`crate::span::SafeIndex`]es the spans yield.

du_t3::setup!();
use du_t3::std::{TBool, TNat};

use crate::Shape2;
use crate::buffer::BufferStorage;
use crate::layout::{Contiguous, LayoutToRuntime, ShapeNumel, TensorLayout};
use crate::size::Size;
use crate::span::DimSpan;
use crate::tensor::{ContiguousTensor, Tensor};

/// Materializes any strided, transposed, broadcast, or sliced [`Tensor`] into a
/// freshly allocated row-major [`ContiguousTensor`].
pub fn to_contiguous<NDims, L, BufLen, B>(
    tensor: &Tensor<NDims, L, BufLen, B>,
) -> ContiguousTensor<TensorLayout::Shape<NDims, L>>
where
    NDims: TNat::AsTrait,
    L: TensorLayout::AsTrait<NDims>,
    BufLen: Size::AsTrait,
    B: BufferStorage::Interface<BufLen>,
    (): Size::ToUSize::CanCall<BufLen>,
    (): ShapeNumel::CanCall<TensorLayout::Shape<NDims, L>>,
    (): Size::ToUSize::CanCall<ShapeNumel::Call<TensorLayout::Shape<NDims, L>>>,
    (): Contiguous::CanCall<TensorLayout::Shape<NDims, L>>,
    (): LayoutToRuntime::CanCall<NDims, L>,
    (): TensorLayout::Cosize::CanCall<NDims, L>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<NDims, L>, BufLen>,
    Size::Le::Call<TensorLayout::Cosize::Call<NDims, L>, BufLen>: IsDefEq<TBool::True>,
    (): LayoutToRuntime::CanCall<NDims, Contiguous::Call<TensorLayout::Shape<NDims, L>>>,
    (): TensorLayout::Cosize::CanCall<NDims, Contiguous::Call<TensorLayout::Shape<NDims, L>>>,
    (): Size::Le::CanCall<
        TensorLayout::Cosize::Call<NDims, Contiguous::Call<TensorLayout::Shape<NDims, L>>>,
        ShapeNumel::Call<TensorLayout::Shape<NDims, L>>,
    >,
    Size::Le::Call<
        TensorLayout::Cosize::Call<NDims, Contiguous::Call<TensorLayout::Shape<NDims, L>>>,
        ShapeNumel::Call<TensorLayout::Shape<NDims, L>>,
    >: IsDefEq<TBool::True>,
{
    let mut out = ContiguousTensor::<TensorLayout::Shape<NDims, L>>::zeros();
    for (dst, src) in out.layout_span().zip(tensor.layout_span()) {
        out[dst] = tensor[src];
    }
    out
}

/// Elementwise addition of any two [`Tensor`]s with definitionally equal
/// compile-time shapes, regardless of whether either operand is contiguous,
/// transposed, sliced, or broadcast.
///
/// # Compile-time shape checking
///
/// Adding a `[2, 3]` tensor to a `[3, 2]` tensor does not compile:
///
/// ```compile_fail
/// use du_t3_example_tensor::{add, ContiguousTensor, Shape2, Size};
///
/// type Two = Size::lit!(2);
/// type Three = Size::lit!(3);
///
/// let a = ContiguousTensor::<Shape2<Two, Three>>::zeros();
/// let b = ContiguousTensor::<Shape2<Three, Two>>::zeros();
/// let _ = add(&a, &b);
/// ```
pub fn add<NDims, LA, LB, BufA, BufB, BA, BB>(
    a: &Tensor<NDims, LA, BufA, BA>,
    b: &Tensor<NDims, LB, BufB, BB>,
) -> ContiguousTensor<TensorLayout::Shape<NDims, LA>>
where
    NDims: TNat::AsTrait,
    LA: TensorLayout::AsTrait<NDims>,
    LB: TensorLayout::AsTrait<NDims>,
    TensorLayout::Shape<NDims, LA>: IsDefEq<TensorLayout::Shape<NDims, LB>>,
    BufA: Size::AsTrait,
    BufB: Size::AsTrait,
    BA: BufferStorage::Interface<BufA>,
    BB: BufferStorage::Interface<BufB>,
    (): Size::ToUSize::CanCall<BufA>,
    (): Size::ToUSize::CanCall<BufB>,
    (): ShapeNumel::CanCall<TensorLayout::Shape<NDims, LA>>,
    (): Size::ToUSize::CanCall<ShapeNumel::Call<TensorLayout::Shape<NDims, LA>>>,
    (): Contiguous::CanCall<TensorLayout::Shape<NDims, LA>>,
    (): LayoutToRuntime::CanCall<NDims, LA>,
    (): LayoutToRuntime::CanCall<NDims, LB>,
    (): TensorLayout::Cosize::CanCall<NDims, LA>,
    (): TensorLayout::Cosize::CanCall<NDims, LB>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<NDims, LA>, BufA>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<NDims, LB>, BufB>,
    Size::Le::Call<TensorLayout::Cosize::Call<NDims, LA>, BufA>: IsDefEq<TBool::True>,
    Size::Le::Call<TensorLayout::Cosize::Call<NDims, LB>, BufB>: IsDefEq<TBool::True>,
    (): LayoutToRuntime::CanCall<NDims, Contiguous::Call<TensorLayout::Shape<NDims, LA>>>,
    (): TensorLayout::Cosize::CanCall<NDims, Contiguous::Call<TensorLayout::Shape<NDims, LA>>>,
    (): Size::Le::CanCall<
        TensorLayout::Cosize::Call<NDims, Contiguous::Call<TensorLayout::Shape<NDims, LA>>>,
        ShapeNumel::Call<TensorLayout::Shape<NDims, LA>>,
    >,
    Size::Le::Call<
        TensorLayout::Cosize::Call<NDims, Contiguous::Call<TensorLayout::Shape<NDims, LA>>>,
        ShapeNumel::Call<TensorLayout::Shape<NDims, LA>>,
    >: IsDefEq<TBool::True>,
{
    let mut out = ContiguousTensor::<TensorLayout::Shape<NDims, LA>>::zeros();
    for ((dst, ia), ib) in out.layout_span().zip(a.layout_span()).zip(b.layout_span()) {
        out[dst] = a[ia] + b[ib];
    }
    out
}

/// 2D strided matrix multiplication over any two rank-2 [`Tensor`]s of shapes
/// `[R, K]` and `[K, C]`.
///
/// Because `matmul` reads directly through each tensor's compile-time strides,
/// `matmul(&a, &b.transpose())` computes `A * B^T` with zero temporary copy.
///
/// # Compile-time inner-dimension checking
///
/// Multiplying a `[2, 3]` matrix by a `[4, 2]` matrix fails at compile time:
///
/// ```compile_fail
/// use du_t3_example_tensor::{matmul, ContiguousTensor, Shape2, Size};
///
/// type Two = Size::lit!(2);
/// type Three = Size::lit!(3);
/// type Four = Size::lit!(4);
///
/// let a = ContiguousTensor::<Shape2<Two, Three>>::zeros();
/// let b = ContiguousTensor::<Shape2<Four, Two>>::zeros();
/// let _ = matmul(&a, &b);
/// ```
pub fn matmul<R, K, C, LA, LB, BufA, BufB, BA, BB>(
    a: &Tensor<TNat::lit!(2), LA, BufA, BA>,
    b: &Tensor<TNat::lit!(2), LB, BufB, BB>,
) -> ContiguousTensor<Shape2<R, C>>
where
    R: Size::AsTrait,
    K: Size::AsTrait,
    C: Size::AsTrait,
    LA: TensorLayout::AsTrait<TNat::lit!(2), Shape = Shape2<R, K>>,
    LB: TensorLayout::AsTrait<TNat::lit!(2), Shape = Shape2<K, C>>,
    BufA: Size::AsTrait,
    BufB: Size::AsTrait,
    BA: BufferStorage::Interface<BufA>,
    BB: BufferStorage::Interface<BufB>,
    (): Size::ToUSize::CanCall<BufA>,
    (): Size::ToUSize::CanCall<BufB>,
    (): Size::ToUSize::CanCall<R>,
    (): Size::ToUSize::CanCall<C>,
    (): ShapeNumel::CanCall<Shape2<R, C>>,
    (): Size::ToUSize::CanCall<ShapeNumel::Call<Shape2<R, C>>>,
    (): Contiguous::CanCall<Shape2<R, C>>,
    Contiguous::Call<Shape2<R, C>>:
        TensorLayout::AsTrait<TNat::lit!(2), Shape = Shape2<R, C>>,
    (): LayoutToRuntime::CanCall<TNat::lit!(2), LA>,
    (): LayoutToRuntime::CanCall<TNat::lit!(2), LB>,
    (): TensorLayout::Cosize::CanCall<TNat::lit!(2), LA>,
    (): TensorLayout::Cosize::CanCall<TNat::lit!(2), LB>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<TNat::lit!(2), LA>, BufA>,
    (): Size::Le::CanCall<TensorLayout::Cosize::Call<TNat::lit!(2), LB>, BufB>,
    Size::Le::Call<TensorLayout::Cosize::Call<TNat::lit!(2), LA>, BufA>: IsDefEq<TBool::True>,
    Size::Le::Call<TensorLayout::Cosize::Call<TNat::lit!(2), LB>, BufB>: IsDefEq<TBool::True>,
    (): LayoutToRuntime::CanCall<TNat::lit!(2), Contiguous::Call<Shape2<R, C>>>,
    (): TensorLayout::Cosize::CanCall<TNat::lit!(2), Contiguous::Call<Shape2<R, C>>>,
    (): Size::Le::CanCall<
        TensorLayout::Cosize::Call<TNat::lit!(2), Contiguous::Call<Shape2<R, C>>>,
        ShapeNumel::Call<Shape2<R, C>>,
    >,
    Size::Le::Call<
        TensorLayout::Cosize::Call<TNat::lit!(2), Contiguous::Call<Shape2<R, C>>>,
        ShapeNumel::Call<Shape2<R, C>>,
    >: IsDefEq<TBool::True>,
{
    let mut out = ContiguousTensor::<Shape2<R, C>>::zeros();
    for row in DimSpan::<R>::new() {
        for (dst, col) in out.row_span(row).zip(DimSpan::<C>::new()) {
            out[dst] = a
                .row_span(row)
                .zip(b.col_span(col))
                .map(|(ia, ib)| a[ia] * b[ib])
                .sum();
        }
    }
    out
}
