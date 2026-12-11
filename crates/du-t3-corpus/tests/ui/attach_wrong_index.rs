//! Definition-time indexed return mismatch on an ad-hoc attachment (zero call
//! sites): attaching a length-1 `VecConst` to `VecEndo` (which requires
//! `N = V::N`) fails immediately on `VecEndo::ReturnCheck` with `E0271`.
//! EXPECT_ERROR: E0271
//! EXPECT_SUBSTRING: Succ<Zero>

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    impl<V: du_t3_corpus::Vec::AsTrait<Nat::AsType>>
        BadVecConst = VecConst<V> as VecEndo<T = Nat::AsType>(V);
}
