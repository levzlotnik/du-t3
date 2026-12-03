//! `List<T>`: polymorphic cons-lists with literals, `Append`, `Length`,
//! `Map`, `Snoc`, and `Reverse`.

use du_t3_core::prelude::*;

use super::{Fn1, Nat};

du_t3_macros::program! {
    /// A polymorphic cons-list.
    zenum List<T: Type> {
        Nil<T>,
        Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>>,
    }

    impl List {
        /// List literal: `List::lit![T]` (or `List::lit![T;]`) is the empty
        /// list, and `List::lit![T; a, b, c]` (an optional trailing comma is
        /// accepted) is `Cons<T, a, Cons<T, b, Cons<T, c, Nil<T>>>>`. Every
        /// path is `$crate`-relative, so the macro works from any crate
        /// without `List` in scope.
        pub macro_rules! lit {
            ($T:ty) => { $crate::List::Nil<$T> };
            ($T:ty;) => { $crate::List::Nil<$T> };
            ($T:ty; $last:ty) => { $crate::List::Cons<$T, $last, $crate::List::Nil<$T>> };
            ($T:ty; $head:ty, $($tail:tt)*) => {
                $crate::List::Cons<$T, $head, $crate::List::lit![$T; $($tail)*]>
            };
        }
    }

    impl<T: Type> List<T> {
        /// The receiver followed by `L2`.
        zfn Append<Self, L2: List::AsTrait<T>>: List::AsTrait<T> {
            use List::intro::*;
            match Self {
                Nil<T> => L2,
                Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                    Cons<T, Head, Append::Call<T, Tail, L2>>,
            }
        }

        /// The number of elements of the receiver.
        zfn Length<Self>: Nat::AsTrait {
            use List::intro::*;
            match Self {
                Nil<T> => Nat::Zero,
                Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                    Nat::Succ<Length::Call<T, Tail>>,
            }
        }

        /// Apply `F` to every element of the receiver.
        zfn Map<U: Type, F: Fn1::AsTrait<T, U>, Self>: List::AsTrait<U> {
            use List::intro::*;
            match Self {
                Nil<T> => Nil<U>,
                Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                    Cons<U, Fn1::Apply<T, U, F, Head>, Map::Call<T, U, F, Tail>>,
            }
        }

        /// The receiver with `X` appended at its end.
        zfn Snoc<Self, X: TypeCheck<T>>: List::AsTrait<T> {
            use List::intro::*;
            match Self {
                Nil<T> => Cons<T, X, Nil<T>>,
                Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                    Cons<T, Head, Snoc::Call<T, Tail, X>>,
            }
        }

        /// The receiver with its elements in reverse order.
        zfn Reverse<Self>: List::AsTrait<T> {
            use List::intro::*;
            match Self {
                Nil<T> => Nil<T>,
                Cons<T, Head: TypeCheck<T>, Tail: List::AsTrait<T>> =>
                    List::Snoc::Call<T, Reverse::Call<T, Tail>, Head>,
            }
        }
    }
}
