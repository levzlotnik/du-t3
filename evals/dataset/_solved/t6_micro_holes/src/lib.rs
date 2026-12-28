//! Micro-task: five focused completions spanning `zfn`, compute blocks,
//! dependent records, Pi attachments, and runtime reification.

du_t3::setup!();
use du_t3::std::{TFn, TNat};

du_t3::program! {
    extern TFn is decl zfn;
    use TNat::Add is zfn;

    /// A dependent pair of natural numbers.
    zstruct NatPair {
        type Fst: TNat::Value;
        type Snd: TNat::Value;
    }

    /// Unary natural-number function signature.
    decl zfn NatFn {} <N: TNat::Value> -> TNat::Value;

    /// Successor.
    zfn Inc<N: TNat::Value>: TNat::Value {
        TNat::Succ<N>
    }

    /// Add two naturals, then increment the sum.
    zfn SumSucc<A: TNat::Value, B: TNat::Value>: TNat::Value {
        let Sum: TNat::Value = TNat::Add<A, B>;
        TNat::Succ<Sum>
    }

    /// Build a [`NatPair`] from two values.
    zfn MakePair<A: TNat::Value, B: TNat::Value>: NatPair::Value {
        NatPair::Value {
            type Fst = A;
            type Snd = B;
        }
    }

    /// Double a natural number.
    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    impl zfn NatFn {} for Double<N>;
    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<N>;

    /// Add two naturals as a named `zfn`.
    zfn AddZ<A: TNat::Value, B: TNat::Value>: TNat::Value {
        TNat::Add<A, B>
    }

    /// Reify `A + B` at runtime.
    pub fn add_usize<A: TNat::Value, B: TNat::Value>() -> usize
    where
        AddZ<A, B>: TNat::Value,
        Eval<AddZ<A, B>>: TNat::Reify,
    {
        TNat::to_usize::<AddZ<A, B>>()
    }
}