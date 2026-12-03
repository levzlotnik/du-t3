//! `Vec<T>`: length-indexed vectors with literals, `Append`, `Head`, `Tail`,
//! `Zip`, `Map`, `Snoc`, `Reverse`, and `Index`.

use du_t3_core::prelude::*;

use super::{Fin, Fn1, Nat, Pair};

du_t3_macros::program! {
    /// A vector of exactly `N` elements of type `T`.
    zenum Vec<T: Type>: <N: Nat::AsTrait> -> Type {
        VNil<T> => Vec::AsTrait<T, N = Nat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T, N = NPrev>>
            => Vec::AsTrait<T, N = Nat::Succ<NPrev>>,
    }

    /// Large-eliminating discriminator (`Zero => P`, `Succ<_> => Unit::AsType`).
    /// A term of `IfSuccOr<P, M>` can only be built for `M = Zero` from a
    /// `P` (for `Succ(_)` the type collapses to the single-inhabitant
    /// `Unit::AsType`), so `Vec::HeadHelper` takes one as the constructive
    /// evidence that its vector is a `VCons`.
    zfn IfSuccOr<P: Type, M: Nat::AsTrait>: Type {
        use Nat::intro::*;
        match M as Nat::AsTrait {
            Zero => P,
            Succ<K: Nat::AsTrait> => Unit::AsType,
        }
    }

    impl Vec {
        /// Vector literal: `Vec::lit![T]` (or `Vec::lit![T;]`) is the empty
        /// vector, and `Vec::lit![T; a, b, c]` (an optional trailing comma is
        /// accepted) is `VCons<T, a, VCons<T, b, VCons<T, c, VNil<T>>>>`, a
        /// vector of length three. Every path is `$crate`-relative, so the
        /// macro works from any crate without `Vec` in scope.
        pub macro_rules! lit {
            ($T:ty) => { $crate::Vec::VNil<$T> };
            ($T:ty;) => { $crate::Vec::VNil<$T> };
            ($T:ty; $last:ty) => { $crate::Vec::VCons<$T, $last, $crate::Vec::VNil<$T>> };
            ($T:ty; $head:ty, $($tail:tt)*) => {
                $crate::Vec::VCons<$T, $head, $crate::Vec::lit![$T; $($tail)*]>
            };
        }
    }

    impl<T: Type> Vec<T> {
        /// The receiver followed by `V2`: a vector of length
        /// `Add<Self::N, V2::N>`.
        zfn Append<Self, V2: Vec::AsTrait<T>>:
            Vec::AsTrait<T, N = Nat::Add::Call<Self::N, V2::N>>
        {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => V2,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                    VCons<T, Head, Append::Call<T, Tail, V2>>,
            }
        }

        /// The first element of `V`, given `H`: a term of `IfSuccOr<T, V::N>`
        /// that is only constructible when `V` is a `VCons`.
        zfn HeadHelper<V: Vec::AsTrait<T>, H: TypeCheck<IfSuccOr::Call<T, V::N>>>: TypeCheck<T> {
            use Vec::intro::*;
            match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
                VNil<T> => H,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Head,
            }
        }

        /// The first element of the receiver, a non-empty vector of length
        /// `Succ<K>`.
        zfn Head<K: Nat::AsTrait, Self<N = Nat::Succ<K>>>: TypeCheck<T> {
            Vec::HeadHelper::Call<T, Self, Unit::Tt>
        }

        /// All but the first element of `V`: a vector of length `Pred<V::N>`,
        /// empty when `V` is empty.
        zfn TailHelper<V: Vec::AsTrait<T>>:
            Vec::AsTrait<T, N = Nat::Pred::Call<V::N>>
        {
            use Vec::intro::*;
            match V as Vec::AsTrait<T, N: Nat::AsTrait = V::N> {
                VNil<T> => VNil<T>,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> => Tail,
            }
        }

        /// All but the first element of the receiver, a non-empty vector of
        /// length `Succ<K>`: a vector of length `K`.
        zfn Tail<K: Nat::AsTrait, Self<N = Nat::Succ<K>>>: Vec::AsTrait<T, N = K> {
            Vec::TailHelper::Call<T, Self>
        }

        /// The receiver and `V2` (of the same length) paired element-wise.
        zfn Zip<U: Type, V2: Vec::AsTrait<U, N = Self::N>, Self>:
            Vec::AsTrait<Pair::AsType<T, U>, N = Self::N>
        {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => VNil<Pair::AsType<T, U>>,
                VCons<T, H1: TypeCheck<T>, T1s: Vec::AsTrait<T>> => VCons<
                    Pair::AsType<T, U>,
                    Pair::AsTrait<T, U> {
                        type Fst = H1;
                        type Snd = Vec::Head::Call<U, T1s::N, V2>;
                    },
                    Zip::Call<T, U, Vec::Tail::Call<U, T1s::N, V2>, T1s>,
                >,
            }
        }

        /// Apply `F` to every element of the receiver, keeping its length.
        zfn Map<U: Type, F: Fn1::AsTrait<T, U>, Self>: Vec::AsTrait<U, N = Self::N> {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => VNil<U>,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                    VCons<U, Fn1::Apply<T, U, F, Head>, Map::Call<T, U, F, Tail>>,
            }
        }

        /// The receiver with `X` appended at its end: a vector of length
        /// `Succ<Self::N>`.
        zfn Snoc<Self, X: TypeCheck<T>>: Vec::AsTrait<T, N = Nat::Succ<Self::N>> {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => VCons<T, X, VNil<T>>,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                    VCons<T, Head, Snoc::Call<T, Tail, X>>,
            }
        }

        /// The receiver with its elements in reverse order: by appending the
        /// head of every `VCons` to the reversed tail with `Snoc`, the
        /// length `Self::N` is preserved definitionally, with no equality
        /// proof involved.
        zfn Reverse<Self>: Vec::AsTrait<T, N = Self::N> {
            use Vec::intro::*;
            match Self as Vec::AsTrait<T, N: Nat::AsTrait = Self::N> {
                VNil<T> => VNil<T>,
                VCons<T, Head: TypeCheck<T>, Tail: Vec::AsTrait<T>> =>
                    Vec::Snoc::Call<T, Reverse::Call<T, Tail>, Head>,
            }
        }

        /// The element of the receiver at index `I`. The receiver's length
        /// is tied to the bound of `I`, so the match on `I` alone drives the
        /// recursion: `FZero<K>` selects the head, and `FSucc<Prev>` indexes
        /// the tail, whose length `Prev::N` is exactly the bound of `Prev`.
        zfn Index<Self<N = I::N>, I: Fin::AsTrait>: TypeCheck<T> {
            use Fin::intro::*;
            match I as Fin::AsTrait<N: Nat::AsTrait = I::N> {
                FZero<K: Nat::AsTrait> => Vec::Head::Call<T, K, Self>,
                FSucc<Prev: Fin::AsTrait> => Index::Call<T, Vec::Tail::Call<T, Prev::N, Self>, Prev>,
            }
        }
    }
}
