//! Runtime invariant gates for [`crate::Bounded`] witnesses.
//!
//! The `compile_fail` examples in this module are part of the task contract:
//! they prove that rustc rejects capacity and bounds violations.

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    use TNat::{Le, Lt} is zfn;

    /// Return `Cap` at runtime, requiring `Len <= Cap`.
    ///
    /// Violating the capacity invariant fails to compile:
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_ds_t8_compile_fail_authoring::gates::assert_capacity;
    /// let _ = assert_capacity::<TNat::lit!(5), TNat::lit!(4)>();
    /// ```
    pub fn assert_capacity<Len: TNat::Value, Cap: TNat::Value>() -> usize
    where
        TNat::Le<Len, Cap> := TBool::True,
        Eval<Cap>: TNat::Reify,
    {
        TNat::to_usize::<Cap>()
    }

    /// Return the next writable slot `Len`, requiring `Len < Cap`.
    ///
    /// Writing at or past the capacity fails to compile:
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_ds_t8_compile_fail_authoring::gates::write_slot;
    /// let _ = write_slot::<TNat::lit!(4), TNat::lit!(4)>();
    /// ```
    pub fn write_slot<Len: TNat::Value, Cap: TNat::Value>() -> usize
    where
        TNat::Lt<Len, Cap> := TBool::True,
        Eval<Len>: TNat::Reify,
    {
        TNat::to_usize::<Len>()
    }
}