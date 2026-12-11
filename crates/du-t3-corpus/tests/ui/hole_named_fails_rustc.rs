//! A named typed hole `?goal` implements only `Dtt::Expr` (never `Eval`,
//! `InferType`, `Type`, or any `AsTrait`), so unfinished programs always fail
//! plain `rustc` with `E0277`.
//!
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Todo<N: TNat::AsTrait>: TNat::AsTrait {
        ?goal
    }
}
