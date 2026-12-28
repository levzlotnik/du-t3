//! Strided runtime kernels operating on any [`Tensor`] (contiguous,
//! transposed, sliced, or broadcast) by walking the [`crate::span`] iterators of
//! each view.
//!
//! Every kernel carries `Size::Le<Cosize, BufLen> := TBool::True` in its
//! `where` clause, so `Cosize(L) <= BufLen` — the side condition that
//! makes every yielded offset addressable — is discharged by `rustc`'s trait
//! solver instead of at runtime. Kernels are plain `safe` Rust: they index
//! tensors with the [`crate::span::SafeIndex`]es the spans yield.

du_t3::setup!();
use du_t3::std::{TBool, TNat, TVec};

use crate::Shape2;
use crate::buffer::BufferStorage;
use crate::layout::{ColExtent, Contiguous, RowExtent, RuntimeLayout, RuntimeVec, TensorLayout};
use crate::size::{Size, USize};
use crate::span::DimSpan;
use crate::tensor::{ContiguousTensor, Tensor};

du_t3::program! {
    use crate::layout::{
        LayoutToRuntime, NatVecToRuntime, RowMajorStrides, ShapeNumel, SizeVecToRuntime,
    } is zfn;
    extern crate::size::Size::ToUSize is zfn;

    /// Materializes any strided, transposed, broadcast, or sliced [`Tensor`] into a
    /// freshly allocated row-major [`ContiguousTensor`].
    pub fn to_contiguous<NDims, L, BufLen, B>(
        tensor: &Tensor<NDims, L, BufLen, B>,
    ) -> ContiguousTensor<TensorLayout::Shape<NDims, L>>
    where
        NDims: TNat::Value,
        L: TensorLayout::Value<NDims>,
        BufLen: Size::Value,
        B: BufferStorage::Interface<BufLen>,
        Size::ToUSize<BufLen>: USize::Value,
        TensorLayout::Shape<NDims, L>: TVec::Intro<Size::AsType, N = NDims>,
        RowMajorStrides<TensorLayout::Shape<NDims, L>>: TVec::Value<TNat::AsType, N := NDims>,
        SizeVecToRuntime<TensorLayout::Shape<NDims, L>>: RuntimeVec::Value,
        NatVecToRuntime<RowMajorStrides<TensorLayout::Shape<NDims, L>>>: RuntimeVec::Value,
        ShapeNumel<TensorLayout::Shape<NDims, L>>: Size::Value,
        Size::ToUSize<Eval<ShapeNumel<TensorLayout::Shape<NDims, L>>>>: USize::Value,
        LayoutToRuntime<NDims, L>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<NDims, L>, BufLen> := TBool::True,
        Size::Le<
            TensorLayout::Cosize<NDims, Contiguous<TensorLayout::Shape<NDims, L>>>,
            Eval<ShapeNumel<TensorLayout::Shape<NDims, L>>>,
        > := TBool::True,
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
        NDims: TNat::Value,
        LA: TensorLayout::Value<NDims>,
        LB: TensorLayout::Value<NDims>,
        TensorLayout::Shape<NDims, LA> := TensorLayout::Shape<NDims, LB>,
        TensorLayout::Shape<NDims, LA>: TVec::Intro<Size::AsType, N = NDims>,
        RowMajorStrides<TensorLayout::Shape<NDims, LA>>: TVec::Value<TNat::AsType, N := NDims>,
        SizeVecToRuntime<TensorLayout::Shape<NDims, LA>>: RuntimeVec::Value,
        SizeVecToRuntime<TensorLayout::Shape<NDims, LB>>: RuntimeVec::Value,
        NatVecToRuntime<RowMajorStrides<TensorLayout::Shape<NDims, LA>>>: RuntimeVec::Value,
        BufA: Size::Value,
        BufB: Size::Value,
        BA: BufferStorage::Interface<BufA>,
        BB: BufferStorage::Interface<BufB>,
        Size::ToUSize<BufA>: USize::Value,
        Size::ToUSize<BufB>: USize::Value,
        ShapeNumel<TensorLayout::Shape<NDims, LA>>: Size::Value,
        Size::ToUSize<Eval<ShapeNumel<TensorLayout::Shape<NDims, LA>>>>: USize::Value,
        LayoutToRuntime<NDims, LA>: RuntimeLayout::Value,
        LayoutToRuntime<NDims, LB>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<NDims, LA>, BufA> := TBool::True,
        Size::Le<TensorLayout::Cosize<NDims, LB>, BufB> := TBool::True,
        Size::Le<
            TensorLayout::Cosize<NDims, Contiguous<TensorLayout::Shape<NDims, LA>>>,
            Eval<ShapeNumel<TensorLayout::Shape<NDims, LA>>>,
        > := TBool::True,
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
        R: Size::Value,
        K: Size::Value,
        C: Size::Value,
        LA: TensorLayout::Value<TNat::lit!(2)>,
        LB: TensorLayout::Value<TNat::lit!(2)>,
        Eval<TensorLayout::Shape<TNat::lit!(2), LA>> = Shape2<R, K>,
        Eval<TensorLayout::Shape<TNat::lit!(2), LB>> = Shape2<K, C>,
        RowExtent<LA> := R,
        ColExtent<LB> := C,
        BufA: Size::Value,
        BufB: Size::Value,
        BA: BufferStorage::Interface<BufA>,
        BB: BufferStorage::Interface<BufB>,
        Size::ToUSize<BufA>: USize::Value,
        Size::ToUSize<BufB>: USize::Value,
        Size::ToUSize<R>: USize::Value,
        Size::ToUSize<C>: USize::Value,
        RowMajorStrides<Shape2<R, C>>: TVec::Value<TNat::AsType, N := TNat::lit!(2)>,
        NatVecToRuntime<RowMajorStrides<Shape2<R, C>>>: RuntimeVec::Value,
        ShapeNumel<Shape2<R, C>>: Size::Value,
        Size::ToUSize<Eval<ShapeNumel<Shape2<R, C>>>>: USize::Value,
        LayoutToRuntime<TNat::lit!(2), LA>: RuntimeLayout::Value,
        LayoutToRuntime<TNat::lit!(2), LB>: RuntimeLayout::Value,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), LA>, BufA> := TBool::True,
        Size::Le<TensorLayout::Cosize<TNat::lit!(2), LB>, BufB> := TBool::True,
        Size::Le<
            TensorLayout::Cosize<TNat::lit!(2), Contiguous<Shape2<R, C>>>,
            Eval<ShapeNumel<Shape2<R, C>>>,
        > := TBool::True,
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
}
