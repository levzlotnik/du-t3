//! `TOption<T>`: an optional value, with `IsSome` and `UnwrapOr`.

use du_t3_core::prelude::*;

use super::{TBool, TFn};

du_t3_macros::program! {
    extern TFn is decl zfn;

    /// An optional value of type `T`.
    zenum TOption<T: Type> {
        None<T>,
        Some<T, Val: OfType<T>>,
    }

    impl<T: Type> zenum TOption<T> {
        /// Whether the receiver holds a value.
        zfn IsSome<Self>: TBool::Value {
            use TOption::intro::*;
            use TBool::intro::*;
            match Self {
                None<T> => False,
                Some<T, Val: OfType<T>> => True,
            }
        }

        /// The value of the receiver, or `Default` when there is none.
        zfn UnwrapOr<Self, Default: OfType<T>>: OfType<T> {
            use TOption::intro::*;
            match Self {
                None<T> => Default,
                Some<T, Val: OfType<T>> => Val,
            }
        }

        /// Apply `F: TFn<T, U>` to the contained value, if any.
        zfn Map<Self, U: Type, F: TFn::Value<T, U>>: TOption::Value<U> {
            use TOption::intro::*;
            match Self {
                None<T> => None<U>,
                Some<T, Val: OfType<T>> => Some<U, TFn::App<T, U, F, Val>>,
            }
        }
    }
}
