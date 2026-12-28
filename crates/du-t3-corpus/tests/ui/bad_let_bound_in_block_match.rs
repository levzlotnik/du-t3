//! A bad `let` bound inside `{ let ...; match ... }` is reported directly on
//! the `let` (`Double<N>` is a `Nat`, not a `Mode`) with no `E0275` overflow.
//! EXPECT_ERROR: E0277
//! EXPECT_ABSENT: E0275

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    use du_t3_corpus::Double is zfn;
    zfn BadLetBlockMatch<N: Nat::Value>: Mode::Value {
        {
            let S: Mode::Value = Double<N>;
            match S {
                Mode::Fast => Mode::Safe,
                Mode::Safe => Mode::Fast,
            }
        }
    }
}
