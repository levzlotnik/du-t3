//! Compile-fail authoring task: the dependent domain is provided; the
//! runtime invariant gates and their negative documentation live in
//! [`gates`].

pub mod gates;

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    use TNat::{Le, Lt} is zfn;

    /// A length bounded by a capacity.
    zstruct Bounded {
        type Len: TNat::Value;
        type Cap: TNat::Value;
    }

    /// Construct a [`Bounded`] witness when `Len <= Cap`.
    ///
    /// A length greater than the capacity fails to compile:
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_ds_t8_compile_fail_authoring::{Bounded, MakeBounded};
    /// fn require_bounded<B: Bounded::Value>() {}
    /// require_bounded::<MakeBounded<TNat::lit!(5), TNat::lit!(4)>>();
    /// ```
    zfn MakeBounded<Len: TNat::Value, Cap: TNat::Value>: Bounded::Value
    where
        TNat::Le<Len, Cap> := TBool::True,
    {
        Bounded::Value {
            type Len = Len;
            type Cap = Cap;
        }
    }

    /// Whether another element fits below `Cap`.
    zfn CanWrite<Len: TNat::Value, Cap: TNat::Value>: TBool::Value {
        TNat::Lt<Len, Cap>
    }
}