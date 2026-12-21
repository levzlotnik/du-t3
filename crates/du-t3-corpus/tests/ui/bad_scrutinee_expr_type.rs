//! Bad scrutinee type on an expression scrutinee: matching on `Double<N>`
//! (which has type `Nat::Value`) as `Mode::Value` fails at call/eval time with
//! `E0277`.
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadExprScrut<N: Nat::Value>: Mode::Value {
        use Mode::intro::*;
        match Double<N> as Mode::Value {
            Fast => Fast,
            Safe => Safe,
        }
    }
}

fn force<T: Mode::Value>() {}

pub fn check() {
    force::<BadExprScrut<Nat::Zero>>();
}
