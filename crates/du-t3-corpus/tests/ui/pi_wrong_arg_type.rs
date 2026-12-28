//! Pi application with wrong argument type: passing `TBool::True` to a
//! `TFn<TNat::AsType, TNat::AsType>` fails with `E0271` (or `E0277`).
//! EXPECT_ERROR: E0271 | E0277

du_t3::setup!();
use du_t3::std::{TBool, TFn, TNat};

du_t3::program! {
    extern TFn is decl zfn;
    use TNat::Add is zfn;

    zfn Double<N: TNat::Value>: TNat::Value {
        TNat::Add<N, N>
    }

    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for Double<X>;
}

pub fn bad_arg() {
    fn force<T: HasEval>() {}
    type F = TFn::Lambda<TNat::AsType, TNat::AsType, Double__Lambda>;
    force::<TFn::App<TNat::AsType, TNat::AsType, F, TBool::True>>();
}
