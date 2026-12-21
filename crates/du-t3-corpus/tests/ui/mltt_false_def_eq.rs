//! Non-vacuity control (`FalseDefEq`): asserting `TNat::Add<1, 1> == 3` fails
//! with `E0271`.
//! EXPECT_ERROR: E0271

du_t3::setup!();
use du_t3::std::TNat;

fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

pub fn check() {
    assert_defeq::<TNat::Add<TNat::lit!(1), TNat::lit!(1)>, TNat::lit!(3)>();
}
