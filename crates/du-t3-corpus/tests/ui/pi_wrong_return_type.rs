//! Definition-time return-type mismatch on an `impl zfn` Pi attachment (zero
//! call sites): attaching a `TBool`-returning `zfn` to
//! `TFn { A = TNat::AsType, B = TNat::AsType }` fails immediately on
//! `TFn::Interface::Apply` with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::{TBool, TFn, TNat};

du_t3::program! {
    extern TFn is decl zfn;

    zfn AlwaysTrue<N: TNat::Value>: TBool::Value {
        TBool::True
    }

    impl zfn TFn { A = TNat::AsType, B = TNat::AsType } for AlwaysTrue<N>;
}
