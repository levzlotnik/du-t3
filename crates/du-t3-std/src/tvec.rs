//! `TVec<T>`: length-indexed vectors with literals, `Append`, `Head`, `Tail`,
//! `Zip`, `Map`, `Snoc`, `Reverse`, and `Index`.

use du_t3_core::prelude::*;

use super::{TFn, TFin, TNat, TPair};

du_t3_macros::program! {
    /// A vector of exactly `N` elements of type `T`.
    zenum TVec<T: Type>: <N: TNat::AsTrait> -> Type {
        VNil<T> => TVec::AsTrait<T, N = TNat::Zero>,
        VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T, N = NPrev>>
            => TVec::AsTrait<T, N = TNat::Succ<NPrev>>,
    }

    /// Large-eliminating discriminator (`Zero => P`, `Succ<_> => Unit::AsType`).
    /// A term of `IfSuccOr<P, M>` can only be built for `M = Zero` from a
    /// `P` (for `Succ(_)` the type collapses to the single-inhabitant
    /// `Unit::AsType`), so `TVec::HeadHelper` takes one as the constructive
    /// evidence that its vector is a `VCons`.
    zfn IfSuccOr<P: Type, M: TNat::AsTrait>: Type {
        use TNat::intro::*;
        match M as TNat::AsTrait {
            Zero => P,
            Succ<K: TNat::AsTrait> => Unit::AsType,
        }
    }

    impl TVec {
        /// Vector literal: `TVec::lit![T]` (or `TVec::lit![T;]`) is the empty
        /// vector, and `TVec::lit![T; a, b, c]` (an optional trailing comma is
        /// accepted) is `VCons<T, a, VCons<T, b, VCons<T, c, VNil<T>>>>`, a
        /// vector of length three. Every path is `$crate`-relative, so the
        /// macro works from any crate without `TVec` in scope.
        pub macro_rules! lit {
            ($T:ty) => { $crate::TVec::VNil<$T> };
            ($T:ty;) => { $crate::TVec::VNil<$T> };
            ($T:ty; $last:ty) => { $crate::TVec::VCons<$T, $last, $crate::TVec::VNil<$T>> };
            ($T:ty; $head:ty, $($tail:tt)*) => {
                $crate::TVec::VCons<$T, $head, $crate::TVec::lit![$T; $($tail)*]>
            };
        }
    }

    impl<T: Type> TVec<T> {
        /// The receiver followed by `V2`: a vector of length
        /// `Add<Self::N, V2::N>`.
        zfn Append<Self, V2: TVec::AsTrait<T>>:
            TVec::AsTrait<T, N = TNat::Add::Call<Self::N, V2::N>>
        {
            use TVec::intro::*;
            match Self as TVec::AsTrait<T, N: TNat::AsTrait = Self::N> {
                VNil<T> => V2,
                VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> =>
                    VCons<T, Head, Append::Call<T, Tail, V2>>,
            }
        }

        /// The first element of `V`, given `H`: a term of `IfSuccOr<T, V::N>`
        /// that is only constructible when `V` is a `VCons`.
        zfn HeadHelper<V: TVec::AsTrait<T>, H: TypeCheck<IfSuccOr::Call<T, V::N>>>: TypeCheck<T> {
            use TVec::intro::*;
            match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
                VNil<T> => H,
                VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> => Head,
            }
        }

        /// The first element of the receiver, a non-empty vector of length
        /// `Succ<K>`.
        zfn Head<K: TNat::AsTrait, Self<N = TNat::Succ<K>>>: TypeCheck<T> {
            TVec::HeadHelper::Call<T, Self, Unit::Tt>
        }

        /// All but the first element of `V`: a vector of length `Pred<V::N>`,
        /// empty when `V` is empty.
        zfn TailHelper<V: TVec::AsTrait<T>>:
            TVec::AsTrait<T, N = TNat::Pred::Call<V::N>>
        {
            use TVec::intro::*;
            match V as TVec::AsTrait<T, N: TNat::AsTrait = V::N> {
                VNil<T> => VNil<T>,
                VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> => Tail,
            }
        }

        /// All but the first element of the receiver, a non-empty vector of
        /// length `Succ<K>`: a vector of length `K`.
        zfn Tail<K: TNat::AsTrait, Self<N = TNat::Succ<K>>>: TVec::AsTrait<T, N = K> {
            TVec::TailHelper::Call<T, Self>
        }

        /// The receiver and `V2` (of the same length) paired element-wise.
        zfn Zip<U: Type, V2: TVec::AsTrait<U, N = Self::N>, Self>:
            TVec::AsTrait<TPair::AsType<T, U>, N = Self::N>
        {
            use TVec::intro::*;
            match Self as TVec::AsTrait<T, N: TNat::AsTrait = Self::N> {
                VNil<T> => VNil<TPair::AsType<T, U>>,
                VCons<T, H1: TypeCheck<T>, T1s: TVec::AsTrait<T>> => VCons<
                    TPair::AsType<T, U>,
                    TPair::AsTrait<T, U> {
                        type Fst = H1;
                        type Snd = TVec::Head::Call<U, T1s::N, V2>;
                    },
                    Zip::Call<T, U, TVec::Tail::Call<U, T1s::N, V2>, T1s>,
                >,
            }
        }

        /// Apply `F` to every element of the receiver, keeping its length.
        zfn Map<U: Type, F: TFn::AsTrait<T, U>, Self>: TVec::AsTrait<U, N = Self::N> {
            use TVec::intro::*;
            match Self as TVec::AsTrait<T, N: TNat::AsTrait = Self::N> {
                VNil<T> => VNil<U>,
                VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> =>
                    VCons<U, TFn::Apply<T, U, F, Head>, Map::Call<T, U, F, Tail>>,
            }
        }

        /// The receiver with `X` appended at its end: a vector of length
        /// `Succ<Self::N>`.
        zfn Snoc<Self, X: TypeCheck<T>>: TVec::AsTrait<T, N = TNat::Succ<Self::N>> {
            use TVec::intro::*;
            match Self as TVec::AsTrait<T, N: TNat::AsTrait = Self::N> {
                VNil<T> => VCons<T, X, VNil<T>>,
                VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> =>
                    VCons<T, Head, Snoc::Call<T, Tail, X>>,
            }
        }

        /// The receiver with its elements in reverse order: by appending the
        /// head of every `VCons` to the reversed tail with `Snoc`, the
        /// length `Self::N` is preserved definitionally, with no equality
        /// proof involved.
        zfn Reverse<Self>: TVec::AsTrait<T, N = Self::N> {
            use TVec::intro::*;
            match Self as TVec::AsTrait<T, N: TNat::AsTrait = Self::N> {
                VNil<T> => VNil<T>,
                VCons<T, Head: TypeCheck<T>, Tail: TVec::AsTrait<T>> =>
                    TVec::Snoc::Call<T, Reverse::Call<T, Tail>, Head>,
            }
        }

        /// The element of the receiver at index `I`. The receiver's length
        /// is tied to the bound of `I`, so the match on `I` alone drives the
        /// recursion: `FZero<K>` selects the head, and `FSucc<Prev>` indexes
        /// the tail, whose length `Prev::N` is exactly the bound of `Prev`.
        zfn Index<Self<N = I::N>, I: TFin::AsTrait>: TypeCheck<T> {
            use TFin::intro::*;
            match I as TFin::AsTrait<N: TNat::AsTrait = I::N> {
                FZero<K: TNat::AsTrait> => TVec::Head::Call<T, K, Self>,
                FSucc<Prev: TFin::AsTrait> => Index::Call<T, TVec::Tail::Call<T, Prev::N, Self>, Prev>,
            }
        }
    }
}
