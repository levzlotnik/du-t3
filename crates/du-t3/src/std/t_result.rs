//! `TResult<T, E>`: a success value or an error, with `IsOk`.

use du_t3_core::prelude::*;

use super::{TBool, TFn};

du_t3_macros::program! {
    extern TFn is decl zfn;

    /// Either a success value of type `T` or an error of type `E`.
    zenum TResult<T: Type, E: Type> {
        Ok<T, E, Val: OfType<T>>,
        Err<T, E, ErrVal: OfType<E>>,
    }

    impl<T: Type, E: Type> zenum TResult<T, E> {
        /// Whether the receiver holds a success value.
        zfn IsOk<Self>: TBool::Value {
            use TResult::intro::*;
            use TBool::intro::*;
            match Self {
                Ok<T, E, Val: OfType<T>> => True,
                Err<T, E, ErrVal: OfType<E>> => False,
            }
        }

        /// Apply `F: TFn<T, U>` to a success value, leaving errors unchanged.
        zfn Map<Self, U: Type, F: TFn::Value<T, U>>: TResult::Value<U, E> {
            use TResult::intro::*;
            match Self {
                Ok<T, E, Val: OfType<T>> => Ok<U, E, TFn::App<T, U, F, Val>>,
                Err<T, E, ErrVal: OfType<E>> => Err<U, E, ErrVal>,
            }
        }

        /// Apply `F: TFn<E, E2>` to an error value, leaving successes unchanged.
        zfn MapErr<Self, E2: Type, F: TFn::Value<E, E2>>: TResult::Value<T, E2> {
            use TResult::intro::*;
            match Self {
                Ok<T, E, Val: OfType<T>> => Ok<T, E2, Val>,
                Err<T, E, ErrVal: OfType<E>> => Err<T, E2, TFn::App<E, E2, F, ErrVal>>,
            }
        }
    }
}
