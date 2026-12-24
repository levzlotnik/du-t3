//! Indexed GADTs, domain attachments, and `zstruct` refinements (contains Bugs 2, 4, & 5).

du_t3::setup!();
use du_t3::std::{TNat, TVec};

du_t3::program! {
    /// Extract the first element of a non-empty vector (`N = Succ<K>`).
    zfn NonEmptyHead<T: Type, K: TNat::Value, V: TVec::Value<T, N = TNat::Succ<K>>>: OfType<T> {
        use du_t3::std::TVec::intro::*;
        match V {
            VNil<T> => TNat::Zero,
            VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
        }
    }

    /// A simple two-field record domain.
    zstruct PairBox {
        type Left: TNat::Value;
        type Right: TNat::Value;
    }

    impl zenum PairBox {
        /// Swap `Left` and `Right`.
        zfn Swap<Self>: PairBox::Value {
            PairBox::Value {
                type Left = Self::Right;
                type Right = Self::Left;
            }
        }
    }

    /// A polymorphic single-constructor wrapper domain.
    zenum Wrap<T: Type> {
        One<T, Inner: OfType<T>>,
    }

    impl<T: Type> zenum Wrap<T> {
        /// Unwrap the inner element.
        zfn Unwrap<T: Type, Self>: OfType<T> {
            use Wrap::intro::*;
            match Self {
                One<T, Inner: OfType<T>> => Inner,
            }
        }
    }

    /// Verify a vector's length is definitionally `A + B` and return its length.
    pub fn vec_len_at_sum<A: TNat::Value, B: TNat::Value, V>() -> usize
    where
        V: TVec::Value<TNat::AsType, N = TNat::Add<A, B>>,
        Eval<V::N>: TNat::Reify,
    {
        TNat::to_usize::<V::N>()
    }
}
