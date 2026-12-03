//! `Pair<A, B>`: a two-component record with `Swap`.

use du_t3_core::prelude::*;

du_t3_macros::program! {
    /// A pair of a term of type `A` and a term of type `B`.
    zstruct Pair<A: Type, B: Type> {
        type Fst: TypeCheck<A>;
        type Snd: TypeCheck<B>;
    }

    impl<A: Type, B: Type> Pair<A, B> {
        /// The receiver with its two components exchanged.
        zfn Swap<Self>: Pair::AsTrait<B, A> {
            Pair::AsTrait<B, A> {
                type Fst = Self::Snd;
                type Snd = Self::Fst;
            }
        }
    }
}
