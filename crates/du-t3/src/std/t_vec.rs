//! `TVec<T>`: length-indexed vectors with literals, `Append`, `Head`, `Tail`,
//! `Zip`, `Snoc`, `Reverse`, and `Index`.

use du_t3_core::prelude::*;

use super::{TFin, TFn, TFn2, TNat, TPair};

du_t3_macros::program! {
    use decl zfn TFn;
    use decl zfn TFn2;
    use zfn TNat::Add;

    /// A vector of exactly `N` elements of type `T`.
    zenum TVec<T: Type>: <N: TNat::Value> -> Type {
        VNil<T> => TVec::Value<T, N = TNat::Zero>,
        VCons<T, Head: OfType<T>, Tail: TVec::Value<T, N = NPrev>>
            => TVec::Value<T, N = TNat::Succ<NPrev>>,
    }

    impl zenum TVec {
        /// Vector literal: `TVec::lit![T]` (or `TVec::lit![T;]`) is the empty
        /// vector, and `TVec::lit![T; a, b, c]` (an optional trailing comma is
        /// accepted) is `VCons<T, a, VCons<T, b, VCons<T, c, VNil<T>>>>`, a
        /// vector of length three. Every path is `$crate`-relative, so the
        /// macro works from any crate without `TVec` in scope.
        pub macro_rules! lit {
            ($T:ty) => { $crate::std::TVec::VNil<$T> };
            ($T:ty;) => { $crate::std::TVec::VNil<$T> };
            ($T:ty; $last:ty) => { $crate::std::TVec::VCons<$T, $last, $crate::std::TVec::VNil<$T>> };
            ($T:ty; $head:ty, $($tail:tt)*) => {
                $crate::std::TVec::VCons<$T, $head, $crate::std::TVec::lit![$T; $($tail)*]>
            };
        }
    }

    impl<T: Type> zenum TVec<T> {
        /// The receiver followed by `V2`: a vector of length
        /// `Add<Self::N, V2::N>`.
        zfn Append<Self, V2: TVec::Value<T>>:
            TVec::Value<T, N = TNat::Add<Self::N, V2::N>>
        {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => V2,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                    VCons<T, Head, Append<T, Tail, V2>>,
            }
        }

        /// The first element of the receiver, a non-empty vector of length
        /// `Succ<K>`. `VNil` is impossible under the refined receiver index.
        zfn Head<K: TNat::Value, Self<N = TNat::Succ<K>>>: OfType<T> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
                VNil<T> => !,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Head,
            }
        }

        /// All but the first element of the receiver, a non-empty vector of
        /// length `Succ<K>`: a vector of length `K`. `VNil` is impossible
        /// under the refined receiver index.
        zfn Tail<K: TNat::Value, Self<N = TNat::Succ<K>>>: TVec::Value<T, N = K> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = TNat::Succ<K>> {
                VNil<T> => !,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> => Tail,
            }
        }

        /// The receiver and `V2` (of the same length) paired element-wise.
        zfn Zip<U: Type, V2: TVec::Value<U, N = Self::N>, Self>:
            TVec::Value<TPair::AsType<T, U>, N = Self::N>
        {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => VNil<TPair::AsType<T, U>>,
                VCons<T, H1: OfType<T>, T1s: TVec::Value<T>> => VCons<
                    TPair::AsType<T, U>,
                    TPair::Value<T, U> {
                        type Fst = H1;
                        type Snd = TVec::Head<U, T1s::N, V2>;
                    },
                    Zip<T, U, TVec::Tail<U, T1s::N, V2>, T1s>,
                >,
            }
        }

        /// The receiver with `X` appended at its end: a vector of length
        /// `Succ<Self::N>`.
        zfn Snoc<Self, X: OfType<T>>: TVec::Value<T, N = TNat::Succ<Self::N>> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => VCons<T, X, VNil<T>>,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                    VCons<T, Head, Snoc<T, Tail, X>>,
            }
        }

        /// The receiver with its elements in reverse order.
        zfn Reverse<Self>: TVec::Value<T, N = Self::N> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => VNil<T>,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                    TVec::Snoc<T, Reverse<T, Tail>, Head>,
            }
        }

        /// The element of the receiver at index `I`.
        zfn Index<Self<N = I::N>, I: TFin::Value>: OfType<T> {
            use TFin::intro::*;
            match I as TFin::Value<N: TNat::Value = I::N> {
                FZero<K: TNat::Value> => TVec::Head<T, K, Self>,
                FSucc<Prev: TFin::Value> => Index<T, TVec::Tail<T, Prev::N, Self>, Prev>,
            }
        }

        /// Apply `F: TFn<T, U>` to every element of the receiver, preserving length `Self::N`.
        zfn Map<Self, U: Type, F: TFn::Value<T, U>>: TVec::Value<U, N = Self::N> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => VNil<U>,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                    VCons<U, TFn::App<T, U, F, Head>, Map<T, Tail, U, F>>,
            }
        }

        /// Left fold over a length-indexed vector.
        zfn Foldl<Self, Acc: Type, F: TFn2::Value<Acc, T, Acc>, Init: OfType<Acc>>: OfType<Acc> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => Init,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                    Foldl<T, Tail, Acc, F, TFn2::App<Acc, T, Acc, F, Init, Head>>,
            }
        }

        /// Right fold over a length-indexed vector.
        zfn Foldr<Self, Acc: Type, F: TFn2::Value<T, Acc, Acc>, Init: OfType<Acc>>: OfType<Acc> {
            use TVec::intro::*;
            match Self as TVec::Value<T, N: TNat::Value = Self::N> {
                VNil<T> => Init,
                VCons<T, Head: OfType<T>, Tail: TVec::Value<T>> =>
                    TFn2::App<T, Acc, Acc, F, Head, Foldr<T, Tail, Acc, F, Init>>,
            }
        }
    }
}
