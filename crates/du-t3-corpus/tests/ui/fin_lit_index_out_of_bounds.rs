//! `Fin::lit!(idx below bound)` with `idx >= bound` is rejected by the
//! `builtin_fin_lit!` builtin with a spanned `compile_error!` naming both
//! values.
//! EXPECT_SUBSTRING: Fin literal index 5 must be strictly below bound 5

du_t3::setup!();
use du_t3_corpus::Fin;

type TooBig = Fin::lit!(5 below 5);
