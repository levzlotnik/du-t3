//! A tuple `match` arm whose pattern arity disagrees with the scrutinee tuple
//! is rejected with a spanned `compile_error!`.
//! EXPECT_SUBSTRING: tuple pattern has 1 elements, expected 2

du_t3::setup!();
use du_t3::std::TBool;

du_t3::program! {
    zfn BadArity<A: TBool::Value, B: TBool::Value>: TBool::Value {
        match (A, B) {
            (TBool::True) => TBool::True,
        }
    }
}
