//! `TList<T>`: polymorphic cons-lists with literals, `Append`, `Length`,
//! `Snoc`, and `Reverse`.

use du_t3_core::prelude::*;

use super::{TFn, TFn2, TNat};

du_t3_macros::program! {
    use decl zfn TFn;
    use decl zfn TFn2;

    /// A polymorphic cons-list.
    zenum TList<T: Type> {
        Nil<T>,
        Cons<T, Head: OfType<T>, Tail: TList::Value<T>>,
    }

    impl zenum TList {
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

    impl<T: Type> zenum TList<T> {
        /// The receiver followed by `L2`.
        zfn Append<Self, L2: TList::Value<T>>: TList::Value<T> {
            use TList::intro::*;
            match Self {
                Nil<T> => L2,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    Cons<T, Head, Append<T, Tail, L2>>,
            }
        }

        /// The number of elements of the receiver.
        zfn Length<Self>: TNat::Value {
            use TList::intro::*;
            match Self {
                Nil<T> => TNat::Zero,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    TNat::Succ<Length<T, Tail>>,
            }
        }

        /// The receiver with `X` appended at its end.
        zfn Snoc<Self, X: OfType<T>>: TList::Value<T> {
            use TList::intro::*;
            match Self {
                Nil<T> => Cons<T, X, Nil<T>>,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    Cons<T, Head, Snoc<T, Tail, X>>,
            }
        }

        /// The receiver with its elements in reverse order.
        zfn Reverse<Self>: TList::Value<T> {
            use TList::intro::*;
            match Self {
                Nil<T> => Nil<T>,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    TList::Snoc<T, Reverse<T, Tail>, Head>,
            }
        }

        /// Apply `F: TFn<T, U>` to every element of the receiver.
        zfn Map<Self, U: Type, F: TFn::Value<T, U>>: TList::Value<U> {
            use TList::intro::*;
            match Self {
                Nil<T> => Nil<U>,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    Cons<U, TFn::App<T, U, F, Head>, Map<T, Tail, U, F>>,
            }
        }

        /// Left fold: `Foldl<T, [x0, x1, ...], Acc, F, Init> = F(F(Init, x0), x1) ...`.
        zfn Foldl<Self, Acc: Type, F: TFn2::Value<Acc, T, Acc>, Init: OfType<Acc>>: OfType<Acc> {
            use TList::intro::*;
            match Self {
                Nil<T> => Init,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    Foldl<T, Tail, Acc, F, TFn2::App<Acc, T, Acc, F, Init, Head>>,
            }
        }

        /// Right fold: `Foldr<T, [x0, x1, ...], Acc, F, Init> = F(x0, F(x1, ... Init))`.
        zfn Foldr<Self, Acc: Type, F: TFn2::Value<T, Acc, Acc>, Init: OfType<Acc>>: OfType<Acc> {
            use TList::intro::*;
            match Self {
                Nil<T> => Init,
                Cons<T, Head: OfType<T>, Tail: TList::Value<T>> =>
                    TFn2::App<T, Acc, Acc, F, Head, Foldr<T, Tail, Acc, F, Init>>,
            }
        }
    }
}
