//! Determinism violation: duplicate `Zero` arms produce conflicting
//! `HasEval` / `ArmCheck` impls rejected by coherence (`E0119`).
//! EXPECT_ERROR: E0119

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn Overlap<N: Nat::Value>: Nat::Value {
        use Nat::intro::*;
        match N as Nat::Value {
            Zero => Zero,
            Zero => Succ<Zero>,
            Succ<K: Nat::Value> => K,
        }
    }
}
