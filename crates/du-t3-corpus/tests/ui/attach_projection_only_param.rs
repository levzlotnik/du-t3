//! H2: An attachment interface parameter that appears only inside an
//! associated-type projection (`Fam::Call<N>`) is rejected with a spanned
//! macro `compile_error!` instead of leaking rustc's `E0207`.
//! EXPECT_SUBSTRING: appears only inside an associated-type projection
//! EXPECT_ABSENT: E0207

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn FamId<N: Nat::AsTrait, X: TypeCheck<Fam::Call<N>>>: TypeCheck<Fam::Call<N>> {
        X
    }

    impl<N: Nat::AsTrait, X: TypeCheck<Fam::Call<N>>>
        FamId<N, X> as du_t3::std::TFn<A = Fam::Call<N>, B = Fam::Call<N>>(X);
}
