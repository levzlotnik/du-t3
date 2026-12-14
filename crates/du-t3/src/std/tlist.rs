//! `TList<T>`: polymorphic cons-lists with literals, `Append`, `Length`,
//! `Map`, `Snoc`, and `Reverse`.

use du_t3_core::prelude::*;

use super::{TFn, TNat};

du_t3_macros::program! {
    /// A polymorphic cons-list.
    zenum TList<T: Type> {
        Nil<T>,
        Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>>,
    }

    impl TList {
        /// List literal: `TList::lit![T]` (or `TList::lit![T;]`) is the empty
        /// list, and `TList::lit![T; a, b, c]` (an optional trailing comma is
        /// accepted) is `Cons<T, a, Cons<T, b, Cons<T, c, Nil<T>>>>`. Every
        /// path is `$crate`-relative, so the macro works from any crate
        /// without `TList` in scope.
        pub macro_rules! lit {
            ($T:ty) => { $crate::std::TList::Nil<$T> };
            ($T:ty;) => { $crate::std::TList::Nil<$T> };
            ($T:ty; $last:ty) => { $crate::std::TList::Cons<$T, $last, $crate::std::TList::Nil<$T>> };
            ($T:ty; $head:ty, $($tail:tt)*) => {
                $crate::std::TList::Cons<$T, $head, $crate::std::TList::lit![$T; $($tail)*]>
            };
        }
    }

    impl<T: Type> TList<T> {
        /// The receiver followed by `L2`.
        zfn Append<Self, L2: TList::AsTrait<T>>: TList::AsTrait<T> {
            use TList::intro::*;
            match Self {
                Nil<T> => L2,
                Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>> =>
                    Cons<T, Head, Append::Call<T, Tail, L2>>,
            }
        }

        /// The number of elements of the receiver.
        zfn Length<Self>: TNat::AsTrait {
            use TList::intro::*;
            match Self {
                Nil<T> => TNat::Zero,
                Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>> =>
                    TNat::Succ<Length::Call<T, Tail>>,
            }
        }

        /// Apply `F` to every element of the receiver.
        zfn Map<U: Type, F: TFn::AsTrait<T, U>, Self>: TList::AsTrait<U> {
            use TList::intro::*;
            match Self {
                Nil<T> => Nil<U>,
                Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>> =>
                    Cons<U, TFn::Call<T, U, F, Head>, Map::Call<T, U, F, Tail>>,
            }
        }

        /// The receiver with `X` appended at its end.
        zfn Snoc<Self, X: TypeCheck<T>>: TList::AsTrait<T> {
            use TList::intro::*;
            match Self {
                Nil<T> => Cons<T, X, Nil<T>>,
                Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>> =>
                    Cons<T, Head, Snoc::Call<T, Tail, X>>,
            }
        }

        /// The receiver with its elements in reverse order.
        zfn Reverse<Self>: TList::AsTrait<T> {
            use TList::intro::*;
            match Self {
                Nil<T> => Nil<T>,
                Cons<T, Head: TypeCheck<T>, Tail: TList::AsTrait<T>> =>
                    TList::Snoc::Call<T, Reverse::Call<T, Tail>, Head>,
            }
        }
    }
}
