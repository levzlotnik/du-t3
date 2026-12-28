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
            todo!("validate the runtime length against `N` and build the signal")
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
            todo!("validate the kernel length against `K` and build the layer")
        }
    }

    impl<N: TNat::Value, Out: TNat::Value> Downsample<N, Out> {
        /// Build a stride-2 average-pooling layer with output length `Out`,
        /// where `Eval<Half<N>> = Out`.
        pub fn new() -> Self
        where
            Eval<Half<N>> = Out,
        {
            todo!("build the downsampling layer")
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
    /// A mismatched output shape must fail to compile; author a `compile_fail`
    /// doctest for it.
    pub fn concat<N: TNat::Value, M: TNat::Value, Out: TNat::Value>(
        a: &Signal1D<N>,
        b: &Signal1D<M>,
    ) -> Signal1D<Out>
    where
        Eval<TNat::Add<N, M>> = Out,
    {
        todo!("concatenate the two sample buffers")
    }

    /// Split a signal into floor/ceil halves.
    ///
    /// A wrong right-half shape must fail to compile; author a `compile_fail`
    /// doctest for it.
    pub fn split<N: TNat::Value, OutL: TNat::Value, OutR: TNat::Value>(
        signal: &Signal1D<N>,
    ) -> (Signal1D<OutL>, Signal1D<OutR>)
    where
        Eval<SplitLeft<N>> = OutL,
        Eval<SplitRight<N>> = OutR,
        Eval<OutL>: TNat::Reify,
        Eval<OutR>: TNat::Reify,
    {
        todo!("split the samples into floor/ceil halves")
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
            todo!("run the valid convolution")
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
            todo!("average each non-overlapping pair")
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
/// Applying a layer to an input of the wrong length must fail to compile;
/// author a `compile_fail` doctest for it.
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