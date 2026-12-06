//! Shape-checked tensors and matrices, where `du_t3::program!` proves the
//! element-count and shape equalities that ordinary `Vec<f32>` code would
//! check at runtime.
//!
//! The crate pairs a *type-level* shape `S: TList<TNat>` with a single flat
//! `Vec<f32>`:
//!
//! * [`Numel`] multiplies the dimensions of `S`, [`Rank`] counts them, and
//!   [`ShapeEq`] compares two shapes elementwise.
//! * [`TensorBuf`] is a stateful `zstruct` describing a flat buffer of a fixed
//!   shape, with `len`, `as_slice`, `as_mut_slice`, a defaulted `sum`, and the
//!   auto-emitted object-safe [`TensorBuf::AsDynTrait`].
//! * [`DenseTensor`] wraps `TensorBuf::Data<S, DenseStorage>` and adds
//!   `zeros`, `from_vec`, `add`, and `reshape`; [`matmul`] and [`transpose`]
//!   are plain runtime kernels whose dimension agreement is a compile-time
//!   trait obligation.
//!
//! The opening imports demonstrate that `du_t3::std::*` never shadows Rust's
//! prelude `Vec`, `Option`, or `Result`: the `T*` prefix keeps every
//! type-level domain distinct, so the runtime code below uses the ordinary
//! prelude names unchanged.
//!
//! ```
//! use du_t3::std::TNat;
//! use du_t3_example_tensor::{matmul, DenseTensor, Shape2};
//!
//! type Two = TNat::lit!(2);
//! type Three = TNat::lit!(3);
//!
//! let a = DenseTensor::<Shape2<Two, Three>>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]).unwrap();
//! let b = DenseTensor::<Shape2<Three, Two>>::from_vec(vec![1.0, 0.0, 0.0, 1.0, 1.0, 1.0]).unwrap();
//! let c: DenseTensor<Shape2<Two, Two>> = matmul(&a, &b);
//! assert_eq!(c.as_slice(), &[4.0, 5.0, 10.0, 11.0]);
//! ```

du_t3::setup!();
use du_t3::std::*;

du_t3::program! {
    /// The number of `f32` elements a tensor of shape `S` holds: the product
    /// of all dimensions. The empty shape `Nil` is the empty product,
    /// `TNat::lit!(1)`.
    zfn Numel<S: TList::AsTrait<TNat::AsType>>: TNat::AsTrait {
        use du_t3::std::TList::intro::*;
        match S as TList::AsTrait<TNat::AsType> {
            Nil<TNat::AsType> => TNat::lit!(1),
            Cons<TNat::AsType, Head: TNat::AsTrait, Tail: TList::AsTrait<TNat::AsType>> =>
                TNat::Mul::Call<Head, Numel::Call<Tail>>,
        }
    }

    /// The number of dimensions of shape `S`.
    zfn Rank<S: TList::AsTrait<TNat::AsType>>: TNat::AsTrait {
        TList::Length::Call<TNat::AsType, S>
    }

    /// Elementwise equality of shapes `A` and `B`, including their lengths.
    zfn ShapeEq<
        A: TList::AsTrait<TNat::AsType>,
        B: TList::AsTrait<TNat::AsType>,
    >: TBool::AsTrait {
        use du_t3::std::TList::intro::*;
        match A as TList::AsTrait<TNat::AsType> {
            Nil<TNat::AsType> => match B as TList::AsTrait<TNat::AsType> {
                Nil<TNat::AsType> => TBool::True,
                Cons<TNat::AsType, Head: TNat::AsTrait, Tail: TList::AsTrait<TNat::AsType>> =>
                    TBool::False,
            },
            Cons<TNat::AsType, HeadA: TNat::AsTrait, TailA: TList::AsTrait<TNat::AsType>> =>
                match B as TList::AsTrait<TNat::AsType> {
                    Nil<TNat::AsType> => TBool::False,
                    Cons<TNat::AsType, HeadB: TNat::AsTrait, TailB: TList::AsTrait<TNat::AsType>> =>
                        TBool::And::Call<
                            TNat::EqNat::Call<HeadA, HeadB>,
                            ShapeEq::Call<TailA, TailB>,
                        >,
                },
        }
    }

    /// A flat runtime buffer whose length is the element count of shape `S`.
    /// Every witness implements the storage methods; `sum` is a default body
    /// inherited by all of them.
    zstruct TensorBuf<S: TList::AsTrait<TNat::AsType>> {
        /// The number of stored `f32` elements.
        fn len(&self) -> usize;
        /// The buffer as an immutable slice.
        fn as_slice(&self) -> &[f32];
        /// The buffer as a mutable slice.
        fn as_mut_slice(&mut self) -> &mut [f32];
        /// The sum of the buffer's elements, inherited by every witness.
        fn sum(&self) -> f32 {
            self.as_slice().iter().copied().sum()
        }
    }
}

/// The shape of a rank-1 tensor with `N` elements.
pub type Shape1<N> = TList::lit![TNat::AsType; N];

/// The shape of a rank-2 tensor with `R` rows and `C` columns.
pub type Shape2<R, C> = TList::lit![TNat::AsType; R, C];

/// The shape of a rank-3 tensor with dimensions `D0`, `D1`, and `D2`.
pub type Shape3<D0, D1, D2> = TList::lit![TNat::AsType; D0, D1, D2];

/// A [`TensorBuf`] witness backed by an owned `Vec<f32>`.
pub struct DenseStorage(pub Vec<f32>);

impl<S: TList::AsTrait<TNat::AsType>> TensorBuf::Interface<S> for DenseStorage {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn as_slice(&self) -> &[f32] {
        self.0.as_slice()
    }

    fn as_mut_slice(&mut self) -> &mut [f32] {
        self.0.as_mut_slice()
    }
}

/// A [`TensorBuf`] witness that fills a buffer with a constant value.
pub struct ConstantStorage {
    value: f32,
    data: Vec<f32>,
}

impl ConstantStorage {
    /// Creates a buffer of `len` copies of `value`.
    pub fn filled(value: f32, len: usize) -> Self {
        Self {
            value,
            data: vec![value; len],
        }
    }

    /// The constant value the buffer was filled with.
    pub fn value(&self) -> f32 {
        self.value
    }
}

impl<S: TList::AsTrait<TNat::AsType>> TensorBuf::Interface<S> for ConstantStorage {
    fn len(&self) -> usize {
        self.data.len()
    }

    fn as_slice(&self) -> &[f32] {
        self.data.as_slice()
    }

    fn as_mut_slice(&mut self) -> &mut [f32] {
        self.data.as_mut_slice()
    }
}

/// A shape whose element count is computable at compile time.
///
/// The blanket implementation packages the exact bounds of [`Numel`]: any
/// shape whose `Numel::Call` evaluates and reifies as a `usize` exposes its
/// element count as a `const`.
pub trait ShapeCount {
    /// The number of `f32` elements in a tensor of this shape.
    const ELEMENTS: usize;
}

impl<S: TList::AsTrait<TNat::AsType>> ShapeCount for S
where
    Numel::Body: Numel::Eval<S>,
    Numel::Call<S>: TNat::Reify,
{
    const ELEMENTS: usize = TNat::to_usize::<Numel::Call<S>>();
}

/// A runtime tensor whose flat storage is statically indexed by shape `S`.
///
/// The carrier is a [`TensorBuf::Data`], so it is `#[repr(transparent)]` over
/// [`DenseStorage`] and dereferences to it.
#[repr(transparent)]
pub struct DenseTensor<S: TList::AsTrait<TNat::AsType>>(TensorBuf::Data<S, DenseStorage>);

impl<S: TList::AsTrait<TNat::AsType>> DenseTensor<S> {
    /// Wraps an existing dense storage.
    fn from_storage(storage: DenseStorage) -> Self {
        Self(TensorBuf::Data::new(storage))
    }

    /// The number of stored elements.
    pub fn len(&self) -> usize {
        self.0.as_inner().0.len()
    }

    /// Whether the tensor stores no elements.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The flat element slice.
    pub fn as_slice(&self) -> &[f32] {
        self.0.as_inner().0.as_slice()
    }

    /// The flat element slice, mutably.
    pub fn as_mut_slice(&mut self) -> &mut [f32] {
        self.0.as_inner_mut().0.as_mut_slice()
    }

    /// Elementwise addition. Both operands share the compile-time shape `S`,
    /// so a mismatched pair is rejected by rustc's trait solver.
    ///
    /// # Compile-time shape checking
    ///
    /// Adding a `[2, 3]` tensor to a `[3, 2]` tensor does not compile:
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_tensor::{DenseTensor, Shape2};
    ///
    /// type Two = TNat::lit!(2);
    /// type Three = TNat::lit!(3);
    ///
    /// fn mismatched(
    ///     a: &DenseTensor<Shape2<Two, Three>>,
    ///     b: &DenseTensor<Shape2<Three, Two>>,
    /// ) {
    ///     let _ = a.add(b);
    /// }
    /// ```
    pub fn add(&self, rhs: &Self) -> Self {
        let data = self
            .as_slice()
            .iter()
            .zip(rhs.as_slice().iter())
            .map(|(left, right)| left + right)
            .collect::<Vec<f32>>();
        Self::from_storage(DenseStorage(data))
    }
}

impl<S: TList::AsTrait<TNat::AsType> + ShapeCount> DenseTensor<S> {
    /// A tensor of shape `S` filled with zeros.
    ///
    /// `ShapeCount` is the blanket projection of
    /// `Numel::Body: Numel::Eval<S>` and `Numel::Call<S>: TNat::Reify`.
    pub fn zeros() -> Self {
        Self::from_storage(DenseStorage(vec![0.0; S::ELEMENTS]))
    }

    /// Validates a flat buffer at the runtime boundary and lifts it into a
    /// compile-time-verified tensor of shape `S`.
    ///
    /// The returned `Result` is the ordinary prelude `Result`, not a shadowed
    /// DTT name.
    pub fn from_vec(data: Vec<f32>) -> Result<Self, String> {
        if data.len() == S::ELEMENTS {
            Ok(Self::from_storage(DenseStorage(data)))
        } else {
            Err(format!(
                "tensor shape expects {} elements, but the buffer has {}",
                S::ELEMENTS,
                data.len()
            ))
        }
    }

    /// Changes the shape without copying: the element count is proven equal
    /// at compile time by `Numel::Call<S>: AssertEq<Numel::Call<S2>>`.
    ///
    /// # Compile-time shape checking
    ///
    /// Reshaping `[2, 3]` (six elements) into `[2, 4]` (eight elements) does
    /// not compile:
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_tensor::{DenseTensor, Shape2};
    ///
    /// type Two = TNat::lit!(2);
    /// type Three = TNat::lit!(3);
    /// type Four = TNat::lit!(4);
    ///
    /// fn mismatched(
    ///     tensor: DenseTensor<Shape2<Two, Three>>,
    /// ) -> DenseTensor<Shape2<Two, Four>> {
    ///     tensor.reshape::<Shape2<Two, Four>>()
    /// }
    /// ```
    pub fn reshape<S2>(self) -> DenseTensor<S2>
    where
        S2: TList::AsTrait<TNat::AsType> + ShapeCount,
        Numel::Body: Numel::Eval<S> + Numel::Eval<S2>,
        Numel::Call<S>: AssertEq<Numel::Call<S2>>,
    {
        DenseTensor(TensorBuf::Data::new(self.0.into_inner()))
    }
}

/// Multiplies an `R x K` matrix by a `K x C` matrix.
///
/// The shared inner dimension `K` is a single type parameter, so mismatched
/// operands are rejected before any runtime code runs.
///
/// # Compile-time shape checking
///
/// Multiplying a `[2, 3]` matrix by a `[4, 2]` matrix does not compile
/// because the inner dimensions disagree:
///
/// ```compile_fail
/// use du_t3::std::TNat;
/// use du_t3_example_tensor::{matmul, DenseTensor, Shape2};
///
/// type Two = TNat::lit!(2);
/// type Three = TNat::lit!(3);
/// type Four = TNat::lit!(4);
///
/// fn mismatched(
///     a: &DenseTensor<Shape2<Two, Three>>,
///     b: &DenseTensor<Shape2<Four, Two>>,
/// ) {
///     let _ = matmul(a, b);
/// }
/// ```
pub fn matmul<R, K, C>(
    a: &DenseTensor<Shape2<R, K>>,
    b: &DenseTensor<Shape2<K, C>>,
) -> DenseTensor<Shape2<R, C>>
where
    R: TNat::AsTrait + TNat::Reify,
    K: TNat::AsTrait + TNat::Reify,
    C: TNat::AsTrait + TNat::Reify,
{
    let rows = TNat::to_usize::<R>();
    let inner = TNat::to_usize::<K>();
    let cols = TNat::to_usize::<C>();
    let left = a.as_slice();
    let right = b.as_slice();
    let mut data = vec![0.0f32; rows * cols];
    for row in 0..rows {
        for col in 0..cols {
            let mut acc = 0.0f32;
            for step in 0..inner {
                acc += left[row * inner + step] * right[step * cols + col];
            }
            data[row * cols + col] = acc;
        }
    }
    DenseTensor::from_storage(DenseStorage(data))
}

/// Transposes an `R x C` matrix into a `C x R` matrix.
pub fn transpose<R, C>(a: &DenseTensor<Shape2<R, C>>) -> DenseTensor<Shape2<C, R>>
where
    R: TNat::AsTrait + TNat::Reify,
    C: TNat::AsTrait + TNat::Reify,
{
    let rows = TNat::to_usize::<R>();
    let cols = TNat::to_usize::<C>();
    let source = a.as_slice();
    let mut data = vec![0.0f32; rows * cols];
    for row in 0..rows {
        for col in 0..cols {
            data[col * rows + row] = source[row * cols + col];
        }
    }
    DenseTensor::from_storage(DenseStorage(data))
}

/// Bundles storage witnesses of one compile-time shape `S` behind the
/// auto-emitted object-safe [`TensorBuf::AsDynTrait`], demonstrating
/// heterogeneous runtime dispatch over [`DenseStorage`] and
/// [`ConstantStorage`].
pub fn heterogeneous_buffers<S: TList::AsTrait<TNat::AsType> + 'static>(
    dense: DenseStorage,
    constant: ConstantStorage,
) -> Vec<Box<dyn TensorBuf::AsDynTrait<S>>> {
    vec![
        Box::new(TensorBuf::Data::new(dense)),
        Box::new(TensorBuf::Data::new(constant)),
    ]
}
