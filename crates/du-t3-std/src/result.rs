//! `Result<T, E>`: a success value or an error, with `IsOk`, `Map`, and
//! `MapErr`.

use du_t3_core::prelude::*;

use super::{Bool, Fn1};

du_t3_macros::program! {
    /// Either a success value of type `T` or an error of type `E`.
    zenum Result<T: Type, E: Type> {
        Ok<T, E, Val: TypeCheck<T>>,
        Err<T, E, ErrVal: TypeCheck<E>>,
    }

    impl<T: Type, E: Type> Result<T, E> {
        /// Whether the receiver holds a success value.
        zfn IsOk<Self>: Bool::AsTrait {
            use Result::intro::*;
            use Bool::intro::*;
            match Self {
                Ok<T, E, Val: TypeCheck<T>> => True,
                Err<T, E, ErrVal: TypeCheck<E>> => False,
            }
        }

        /// Apply `F` to the success value of the receiver, keeping any error.
        zfn Map<U: Type, F: Fn1::AsTrait<T, U>, Self>: Result::AsTrait<U, E> {
            use Result::intro::*;
            match Self {
                Ok<T, E, Val: TypeCheck<T>> => Ok<U, E, Fn1::Apply<T, U, F, Val>>,
                Err<T, E, ErrVal: TypeCheck<E>> => Err<U, E, ErrVal>,
            }
        }

        /// Apply `F` to the error of the receiver, keeping any success value.
        zfn MapErr<F2: Type, F: Fn1::AsTrait<E, F2>, Self>: Result::AsTrait<T, F2> {
            use Result::intro::*;
            match Self {
                Ok<T, E, Val: TypeCheck<T>> => Ok<T, F2, Val>,
                Err<T, E, ErrVal: TypeCheck<E>> => Err<T, F2, Fn1::Apply<E, F2, F, ErrVal>>,
            }
        }
    }
}
