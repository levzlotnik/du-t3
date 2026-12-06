//! `TResult<T, E>`: a success value or an error, with `IsOk`, `Map`, and
//! `MapErr`.

use du_t3_core::prelude::*;

use super::{TBool, TFn};

du_t3_macros::program! {
    /// Either a success value of type `T` or an error of type `E`.
    zenum TResult<T: Type, E: Type> {
        Ok<T, E, Val: TypeCheck<T>>,
        Err<T, E, ErrVal: TypeCheck<E>>,
    }

    impl<T: Type, E: Type> TResult<T, E> {
        /// Whether the receiver holds a success value.
        zfn IsOk<Self>: TBool::AsTrait {
            use TResult::intro::*;
            use TBool::intro::*;
            match Self {
                Ok<T, E, Val: TypeCheck<T>> => True,
                Err<T, E, ErrVal: TypeCheck<E>> => False,
            }
        }

        /// Apply `F` to the success value of the receiver, keeping any error.
        zfn Map<U: Type, F: TFn::AsTrait<T, U>, Self>: TResult::AsTrait<U, E> {
            use TResult::intro::*;
            match Self {
                Ok<T, E, Val: TypeCheck<T>> => Ok<U, E, TFn::Apply<T, U, F, Val>>,
                Err<T, E, ErrVal: TypeCheck<E>> => Err<U, E, ErrVal>,
            }
        }

        /// Apply `F` to the error of the receiver, keeping any success value.
        zfn MapErr<F2: Type, F: TFn::AsTrait<E, F2>, Self>: TResult::AsTrait<T, F2> {
            use TResult::intro::*;
            match Self {
                Ok<T, E, Val: TypeCheck<T>> => Ok<T, F2, Val>,
                Err<T, E, ErrVal: TypeCheck<E>> => Err<T, F2, TFn::Apply<E, F2, F, ErrVal>>,
            }
        }
    }
}
