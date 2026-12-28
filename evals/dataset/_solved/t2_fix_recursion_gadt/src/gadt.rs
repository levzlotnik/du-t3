//! Indexed GADTs, dependent records, and definitional-equality indices.

du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    extern TNat::Add is zfn;

    /// Extract the first element of a non-empty vector (`N = Succ<K>`).
    zfn NonEmptyHead<T: Type, K: TNat::Value, V: TVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        use du_t3::std::TVec::intro::*;
        match V as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
            VNil<T> => !,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
        }
    }

    /// A simple two-field record domain.
    zstruct PairBox {
        type Left: TNat::Value;
        type Right: TNat::Value;
    }

    impl zstruct PairBox {
        /// Swap `Left` and `Right`.
        zfn Swap<Self>: PairBox::Value {
            PairBox::Value {
                type Left = Self::Right;
                type Right = Self::Left;
            }
        }
    }

    /// Build a [`PairBox`] from two naturals.
    zfn MkPair<A: TNat::Value, B: TNat::Value>: PairBox::Value {
        PairBox::Value {
            type Left = A;
            type Right = B;
        }
    }

    /// A polymorphic single-constructor wrapper domain.
    zenum Wrap<T: Type> {
        One<T, Inner: OfType<T>>,
    }

    impl<T: Type> zenum Wrap<T> {
        /// Unwrap the inner element.
        zfn Unwrap<Self>: OfType<T> {
            use Wrap::intro::*;
            match Self {
                One<T, Inner: OfType<T>> => Inner,
            }
        }
    }

    /// Verify a vector's length is definitionally `A + B` and return it.
    pub fn vec_len_at_sum<A: TNat::Value, B: TNat::Value, V>() -> usize
    where
        TNat::Add<A, B>: TNat::Value,
        V: TVec::Value<TNat::AsType, N := TNat::Add<A, B>>,
        Eval<V::N>: TNat::Reify,
    {
        TNat::to_usize::<V::N>()
    }
}