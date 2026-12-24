//! Runtime invariant gates for [`crate::Bounded`] witnesses.
//!
//! Task: finish both gates with pure `Value`-color `where` clauses and author
//! genuine `compile_fail` doctests proving that rustc rejects capacity and
//! bounds violations.

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Return `Cap` at runtime, requiring `Len <= Cap`.
    pub fn assert_capacity<Len: TNat::Value, Cap: TNat::Value>() -> usize {
        todo!("require `TNat::Le<Len, Cap> := TBool::True` and reify `Cap`")
    }

    /// Return the next writable slot `Len`, requiring `Len < Cap`.
    pub fn write_slot<Len: TNat::Value, Cap: TNat::Value>() -> usize {
        todo!("require `TNat::Lt<Len, Cap> := TBool::True` and reify `Len`")
    }
}