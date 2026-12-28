//! Recursion and compute-block arithmetic routines (contains Bugs 1 & 7).

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    extern TNat::Add is zfn;

    /// Floor division by 2: `Half(0) = 0`, `Half(1) = 0`, `Half(n + 2) = 1 + Half(n)`.
    zfn Half<N: TNat::Value>: TNat::Value {
        match N {
            TNat::Zero => TNat::Zero,
            TNat::Succ<K: TNat::Value> => match K {
                TNat::Zero => TNat::Zero,
                TNat::Succ<K2: TNat::Value> => TNat::Succ<Half<TNat::Succ<K>>>,
            },
        }
    }

    /// Double a natural number: `DoubleNat(n) = n + n`.
    zfn DoubleNat<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    /// Sum three naturals via a multi-step compute block (`A + B + C`).
    zfn SumTriple<A: TNat::Value, B: TNat::Value, C: TNat::Value>: TNat::Value {
        let AB: TNat::Value = TNat::Add<A, B>;
        let Total: TNat::Value = TNat::Add<TNat::Succ<AB>, C>;
        Total
    }
}
