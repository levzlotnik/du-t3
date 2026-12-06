//! `TOption<T>`: an optional value, with `IsSome`, `Map`, and `UnwrapOr`.

use du_t3_core::prelude::*;

use super::{TBool, TFn};

du_t3_macros::program! {
    /// An optional value of type `T`.
    zenum TOption<T: Type> {
        None<T>,
        Some<T, Val: TypeCheck<T>>,
    }

    impl<T: Type> TOption<T> {
        /// Whether the receiver holds a value.
        zfn IsSome<Self>: TBool::AsTrait {
            use TOption::intro::*;
            use TBool::intro::*;
            match Self {
                None<T> => False,
                Some<T, Val: TypeCheck<T>> => True,
            }
        }

        /// Apply `F` to the value of the receiver, if any.
        zfn Map<U: Type, F: TFn::AsTrait<T, U>, Self>: TOption::AsTrait<U> {
            use TOption::intro::*;
            match Self {
                None<T> => None<U>,
                Some<T, Val: TypeCheck<T>> => Some<U, TFn::Apply<T, U, F, Val>>,
            }
        }

        /// The value of the receiver, or `Default` when there is none.
        zfn UnwrapOr<Self, Default: TypeCheck<T>>: TypeCheck<T> {
            use TOption::intro::*;
            match Self {
                None<T> => Default,
                Some<T, Val: TypeCheck<T>> => Val,
            }
        }
    }
}
