//! A `zstruct` `where T: Clone` precondition is checked at the call site:
//! calling `MakeRefined` with a type that is not `Clone` fails with `E0277`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Clone

du_t3::setup!();
use du_t3_corpus::*;

pub struct NotClone;

pub fn apply_without_clone() {
    fn force<T: HasEval>() {}
    force::<MakeRefined<NotClone>>();
}
