//! A `decl zfn` `where T: Clone` precondition is checked at the call site:
//! applying `MkCloned` to a type that is not `Clone` fails with `E0277`.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Clone

use du_t3_corpus::*;

pub struct NotClone;

pub fn apply_without_clone() {
    fn force<T>() {}
    force::<MkCloned::Call<MkCloned::Lambda<MkClonedImpl::AsTerm>, NotClone>>();
}
