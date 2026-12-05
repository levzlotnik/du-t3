//! `Ordering`: the three outcomes of a comparison, with predicate and
//! reversal helpers.

use du_t3_core::prelude::*;

use super::Bool;

du_t3_macros::program! {
    /// The outcome of comparing two values.
    zenum Ordering {
        Less,
        Equal,
        Greater,
    }

    impl Ordering {
        /// Whether the receiver is `Less`.
        zfn IsLess<Self>: Bool::AsTrait {
            use Ordering::intro::*;
            use Bool::intro::*;
            match Self {
                Less => True,
                Equal => False,
                Greater => False,
            }
        }

        /// Whether the receiver is `Equal`.
        zfn IsEqual<Self>: Bool::AsTrait {
            use Ordering::intro::*;
            use Bool::intro::*;
            match Self {
                Less => False,
                Equal => True,
                Greater => False,
            }
        }

        /// Whether the receiver is `Greater`.
        zfn IsGreater<Self>: Bool::AsTrait {
            use Ordering::intro::*;
            use Bool::intro::*;
            match Self {
                Less => False,
                Equal => False,
                Greater => True,
            }
        }

        /// The receiver with `Less` and `Greater` exchanged.
        zfn Reverse<Self>: Ordering::AsTrait {
            use Ordering::intro::*;
            match Self {
                Less => Greater,
                Equal => Equal,
                Greater => Less,
            }
        }

        /// Runtime reification of a type-level ordering.
        pub trait Reify {
            /// The ordering's value.
            const VALUE: ::core::cmp::Ordering;
        }

        impl Reify for Less {
            const VALUE: ::core::cmp::Ordering = ::core::cmp::Ordering::Less;
        }

        impl Reify for Equal {
            const VALUE: ::core::cmp::Ordering = ::core::cmp::Ordering::Equal;
        }

        impl Reify for Greater {
            const VALUE: ::core::cmp::Ordering = ::core::cmp::Ordering::Greater;
        }

        /// Reifies `O` as a `core::cmp::Ordering` at compile time.
        pub const fn to_ordering<O: Reify>() -> ::core::cmp::Ordering {
            O::VALUE
        }
    }
}
