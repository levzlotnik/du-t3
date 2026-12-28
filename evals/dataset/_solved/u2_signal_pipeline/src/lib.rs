//! Typed 1D DSP / neural-net pipelines with `f32` runtime math.
//!
//! Shapes are `TNat` values. `Conv1D`, `Downsample`, `Concat`, `Split`, and
//! `Sequential` all preserve their shape invariants at compile time.

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    /// Floor half: `Half(0) = 0`, `Half(1) = 0`, `Half(n + 2) = 1 + Half(n)`.
    zfn Half<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => TNat::Zero,
                TNat::Succ<K2: TNat::Value> => TNat::Succ<Half<K2>>,
            },
        }
    }

    /// Ceiling half: `CeilHalf(0) = 0`, `CeilHalf(1) = 1`,
    /// `CeilHalf(n + 2) = 1 + CeilHalf(n)`.
    zfn CeilHalf<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => TNat::Succ<TNat::Zero>,
                TNat::Succ<K2: TNat::Value> => TNat::Succ<CeilHalf<K2>>,
            },
        }
    }

    /// Saturating natural subtraction.
    zfn SubNat<N: TNat::Value, M: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => match M {
                TNat::Zero => TNat::Succ<K>,
                TNat::Succ<J: TNat::Value> => SubNat<K, J>,
            },
        }
    }

    /// Valid-convolution output length `N - K + 1` (saturating at zero).
    zfn ConvOut<N: TNat::Value, K: TNat::Value>: TNat::Value {
        match K {
            TNat::Zero => TNat::Succ<N>,
            TNat::Succ<K2: TNat::Value> => SubNat<N, K2>,
        }
    }

    /// Left split length `floor(N / 2)`.
    zfn SplitLeft<N: TNat::Value>: TNat::Value {
        Half<N>
    }

    /// Right split length `ceil(N / 2)`.
    zfn SplitRight<N: TNat::Value>: TNat::Value {
        CeilHalf<N>
    }

    impl<N: TNat::Value> Signal1D<N> {
        /// Build a signal from a vector whose length matches `N`.
        pub fn from_vec(data: Vec<f32>) -> Self
        where
            Eval<N>: TNat::Reify,
        {
            assert_eq!(data.len(), TNat::to_usize::<N>());
            Self {
                data,
                _marker: PhantomData,
            }
        }

        /// Borrow the samples.
        pub fn as_slice(&self) -> &[f32] {
            &self.data
        }

        /// Consume the signal into its samples.
        pub fn into_vec(self) -> Vec<f32> {
            self.data
        }

        /// Number of samples.
        pub fn len(&self) -> usize {
            self.data.len()
        }

        /// Whether the signal has no samples.
        pub fn is_empty(&self) -> bool {
            self.data.is_empty()
        }
    }

    impl<N: TNat::Value, K: TNat::Value, Out: TNat::Value> Conv1D<N, K, Out> {
        /// Build a convolution layer with `K` kernel taps and output length
        /// `Out`, where `Eval<ConvOut<N, K>> = Out`.
        pub fn new(kernel: Vec<f32>) -> Self
        where
            Eval<K>: TNat::Reify,
            Eval<ConvOut<N, K>> = Out,
        {
            assert_eq!(kernel.len(), TNat::to_usize::<K>());
            Self {
                kernel,
                _marker: PhantomData,
            }
        }
    }

    impl<N: TNat::Value, Out: TNat::Value> Downsample<N, Out> {
        /// Build a stride-2 average-pooling layer with output length `Out`,
        /// where `Eval<Half<N>> = Out`.
        pub fn new() -> Self
        where
            Eval<Half<N>> = Out,
        {
            Self {
                _marker: PhantomData,
            }
        }
    }

    impl<A, B> Sequential<A, B> {
        /// Compose two layers.
        pub fn new(first: A, second: B) -> Self {
            Self { first, second }
        }
    }

    /// Concatenate two signals of lengths `N` and `M` into length `Out`,
    /// where `Eval<TNat::Add<N, M>> = Out`.
    ///
    /// A mismatched output shape fails to compile:
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_ds_u2_signal_pipeline::{Signal1D, concat};
    /// let a = Signal1D::<TNat::lit!(2)>::from_vec(vec![1.0, 2.0]);
    /// let b = Signal1D::<TNat::lit!(3)>::from_vec(vec![3.0, 4.0, 5.0]);
    /// let _: Signal1D<TNat::lit!(4)> = concat(&a, &b);
    /// ```
    pub fn concat<N: TNat::Value, M: TNat::Value, Out: TNat::Value>(
        a: &Signal1D<N>,
        b: &Signal1D<M>,
    ) -> Signal1D<Out>
    where
        Eval<TNat::Add<N, M>> = Out,
    {
        let mut data = Vec::with_capacity(a.data.len() + b.data.len());
        data.extend_from_slice(&a.data);
        data.extend_from_slice(&b.data);
        Signal1D {
            data,
            _marker: PhantomData,
        }
    }

    /// Split a signal into floor/ceil halves.
    ///
    /// A wrong right-half shape fails to compile:
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_ds_u2_signal_pipeline::{Signal1D, split};
    /// let input = Signal1D::<TNat::lit!(5)>::from_vec(vec![1.0, 2.0, 3.0, 4.0, 5.0]);
    /// let (_, _): (Signal1D<TNat::lit!(2)>, Signal1D<TNat::lit!(2)>) = split(&input);
    /// ```
    pub fn split<N: TNat::Value, OutL: TNat::Value, OutR: TNat::Value>(
        signal: &Signal1D<N>,
    ) -> (Signal1D<OutL>, Signal1D<OutR>)
    where
        Eval<SplitLeft<N>> = OutL,
        Eval<SplitRight<N>> = OutR,
        Eval<OutL>: TNat::Reify,
        Eval<OutR>: TNat::Reify,
    {
        let left = TNat::to_usize::<OutL>();
        let right = TNat::to_usize::<OutR>();
        let mut left_data = Vec::with_capacity(left);
        let mut right_data = Vec::with_capacity(right);
        left_data.extend_from_slice(&signal.data[..left]);
        right_data.extend_from_slice(&signal.data[left..left + right]);
        (
            Signal1D {
                data: left_data,
                _marker: PhantomData,
            },
            Signal1D {
                data: right_data,
                _marker: PhantomData,
            },
        )
    }

    impl<N: TNat::Value, K: TNat::Value, Out: TNat::Value> Layer for Conv1D<N, K, Out>
    where
        Eval<ConvOut<N, K>> = Out,
        Eval<N>: TNat::Reify,
        Eval<K>: TNat::Reify,
        Eval<Out>: TNat::Reify,
    {
        type In = N;
        type Out = Out;

        fn forward(&self, input: &Signal1D<Self::In>) -> Signal1D<Self::Out> {
            let n = TNat::to_usize::<N>();
            let k = TNat::to_usize::<K>();
            let out = TNat::to_usize::<Out>();
            let mut data = Vec::with_capacity(out);
            for i in 0..out {
                let mut acc = 0.0f32;
                for j in 0..k {
                    acc += input.data[i + j] * self.kernel[j];
                }
                data.push(acc);
            }
            let _ = n;
            Signal1D {
                data,
                _marker: PhantomData,
            }
        }
    }

    impl<N: TNat::Value, Out: TNat::Value> Layer for Downsample<N, Out>
    where
        Eval<Half<N>> = Out,
        Eval<N>: TNat::Reify,
        Eval<Out>: TNat::Reify,
    {
        type In = N;
        type Out = Out;

        fn forward(&self, input: &Signal1D<Self::In>) -> Signal1D<Self::Out> {
            let out = TNat::to_usize::<Out>();
            let mut data = Vec::with_capacity(out);
            for i in 0..out {
                data.push((input.data[2 * i] + input.data[2 * i + 1]) * 0.5);
            }
            Signal1D {
                data,
                _marker: PhantomData,
            }
        }
    }
}

/// A length-indexed one-dimensional signal.
pub struct Signal1D<N: TNat::Value> {
    data: Vec<f32>,
    _marker: PhantomData<fn() -> N>,
}

/// Valid 1D convolution with `K` taps, input length `N`, and output length `Out`.
///
/// Applying a layer to an input of the wrong length fails to compile:
/// ```compile_fail
/// use du_t3::std::TNat;
/// use du_t3_ds_u2_signal_pipeline::{Conv1D, Layer, Signal1D};
/// let layer = Conv1D::<TNat::lit!(5), TNat::lit!(3), TNat::lit!(3)>::new(
///     vec![1.0, 0.0, -1.0],
/// );
/// let input = Signal1D::<TNat::lit!(4)>::from_vec(vec![1.0, 2.0, 3.0, 4.0]);
/// let _ = layer.forward(&input);
/// ```
pub struct Conv1D<N: TNat::Value, K: TNat::Value, Out: TNat::Value> {
    kernel: Vec<f32>,
    _marker: PhantomData<fn() -> (N, K, Out)>,
}

/// Stride-2 average pooling from input length `N` to output length `Out`.
pub struct Downsample<N: TNat::Value, Out: TNat::Value> {
    _marker: PhantomData<fn() -> (N, Out)>,
}

/// A composable layer with a compile-time input and output shape.
pub trait Layer {
    /// Input length.
    type In: TNat::Value;
    /// Output length.
    type Out: TNat::Value;
    /// Run the layer.
    fn forward(&self, input: &Signal1D<Self::In>) -> Signal1D<Self::Out>;
}

/// Sequential composition of two compatible layers.
pub struct Sequential<A, B> {
    first: A,
    second: B,
}

impl<A, B> Layer for Sequential<A, B>
where
    A: Layer,
    B: Layer<In = A::Out>,
{
    type In = A::In;
    type Out = B::Out;

    fn forward(&self, input: &Signal1D<Self::In>) -> Signal1D<Self::Out> {
        let middle = self.first.forward(input);
        self.second.forward(&middle)
    }
}