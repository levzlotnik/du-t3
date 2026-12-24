//! Non-vacuity control (`:=` index bound): a `Fin` whose length is not
//! definitionally `Two` fails the `Fin::Value<N := Two>` bound, proving the
//! `:=` desugaring reaches rustc's solver rather than being ignored.
//! EXPECT_ERROR: E0271|E0277
//! EXPECT_SUBSTRING: IsDefEq

du_t3::setup!();
use du_t3_corpus::*;

type Zero = Nat::Zero;
type One = Nat::Succ<Zero>;
type Two = Nat::Succ<One>;
type Three = Nat::Succ<Two>;

du_t3::program! {
    /// Requires a `Fin` whose length is definitionally `Two`.
    zfn FinAtTwo<I: Fin::Value<N := Two>>: Fin::Value<N := Two> {
        I
    }
}

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

/// `Fin::FZero<Three>` does not satisfy the `N := Two` index bound, so the
/// `:=` form genuinely reaches rustc's solver.
pub fn check() {
    assert_defeq::<FinAtTwo<Fin::FZero<Three>>, Fin::FZero<Three>>();
}
