//! Structural recursion and compute-block arithmetic.

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    /// Floor division by two: `Half(0) = 0`, `Half(1) = 0`,
    /// `Half(n + 2) = 1 + Half(n)`.
    zfn Half<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => TNat::Zero,
                TNat::Succ<K2: TNat::Value> => TNat::Succ<Half<TNat::Succ<TNat::Succ<K2>>>>,
            },
        }
    }

    /// Double a natural number.
    zfn DoubleNat<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    /// Sum three naturals via a compute block.
    zfn SumTriple<A: TNat::Value, B: TNat::Value, C: TNat::Value>: TNat::Value {
        let AB: TNat::Value = TNat::Add<A, B>;
        let Total: TNat::Value = TNat::Add<TNat::Succ<AB>, C>;
        Total
    }
}