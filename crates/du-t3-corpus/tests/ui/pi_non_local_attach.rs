//! Non-local Pi attachment (`impl zfn Sig ... for Target;`) where neither
//! `Sig` nor `Target` is declared in the current `du_t3::program!` block is
//! rejected at macro-expansion time with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: non-local Pi attachment

du_t3::setup!();
use du_t3::std::{TBool, TFn};

du_t3::program! {
    extern TFn is decl zfn;
    use TBool::Not is zfn;

    impl zfn TFn { A = TBool::AsType, B = TBool::AsType } for TBool::Not<B>;
}
