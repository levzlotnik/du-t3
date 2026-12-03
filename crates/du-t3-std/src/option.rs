//! `Option<T>`: an optional value, with `IsSome`, `Map`, and `UnwrapOr`.

use du_t3_core::prelude::*;

use super::{Bool, Fn1};

du_t3_macros::program! {
    /// An optional value of type `T`.
    zenum Option<T: Type> {
        None<T>,
        Some<T, Val: TypeCheck<T>>,
    }

    impl<T: Type> Option<T> {
        /// Whether the receiver holds a value.
        zfn IsSome<Self>: Bool::AsTrait {
            use Option::intro::*;
            use Bool::intro::*;
            match Self {
                None<T> => False,
                Some<T, Val: TypeCheck<T>> => True,
            }
        }

        /// Apply `F` to the value of the receiver, if any.
        zfn Map<U: Type, F: Fn1::AsTrait<T, U>, Self>: Option::AsTrait<U> {
            use Option::intro::*;
            match Self {
                None<T> => None<U>,
                Some<T, Val: TypeCheck<T>> => Some<U, Fn1::Apply<T, U, F, Val>>,
            }
        }

        /// The value of the receiver, or `Default` when there is none.
        zfn UnwrapOr<Self, Default: TypeCheck<T>>: TypeCheck<T> {
            use Option::intro::*;
            match Self {
                None<T> => Default,
                Some<T, Val: TypeCheck<T>> => Val,
            }
        }
    }
}
