//! 2-index non-`N` GADT (`Matrix<Rows, Cols>`): returning a matrix with wrong
//! `Cols` index on the `Empty` arm fails at definition time with `E0271`
//! (proving index checking never hardcodes index name `N`).
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zenum Matrix<T: Type>: <Rows: TNat::Value, Cols: TNat::Value> -> Type {
        Empty<T, C: TNat::Value> => Matrix::Value<T, Rows = TNat::Zero, Cols = C>,
        AddRow<T, R: TNat::Value, C: TNat::Value, Rest: Matrix::Value<T, Rows = R, Cols = C>>
            => Matrix::Value<T, Rows = TNat::Succ<R>, Cols = C>,
    }

    impl<T: Type> zenum Matrix<T> {
        zfn BadAddRow<Self>: Matrix::Value<T, Rows = TNat::Succ<Self::Rows>, Cols = Self::Cols> {
            match Self {
                Matrix::Empty<T, C: TNat::Value> =>
                    Matrix::AddRow<T, TNat::Zero, TNat::Succ<C>, Matrix::Empty<T, TNat::Succ<C>>>,
                Matrix::AddRow<T, R: TNat::Value, C: TNat::Value, Rest: Matrix::Value<T, Rows = R, Cols = C>> =>
                    Matrix::AddRow<T, TNat::Succ<R>, C, Matrix::AddRow<T, R, C, Rest>>,
            }
        }
    }
}
