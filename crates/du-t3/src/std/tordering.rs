//! `TOrdering`: the three outcomes of a comparison, with predicate and
//! reversal helpers.

use du_t3_core::prelude::*;

use super::TBool;

du_t3_macros::program! {
    /// The outcome of comparing two values.
    zenum TOrdering {
        Less,
        Equal,
        Greater,
    }

    impl zenum TOrdering {
        /// Whether the receiver is `Less`.
        zfn IsLess<Self>: TBool::Value {
            use TOrdering::intro::*;
            use TBool::intro::*;
            match Self {
                Less => True,
                Equal => False,
                Greater => False,
            }
        }

        /// Whether the receiver is `Equal`.
        zfn IsEqual<Self>: TBool::Value {
            use TOrdering::intro::*;
            use TBool::intro::*;
            match Self {
                Less => False,
                Equal => True,
                Greater => False,
            }
        }

        /// Whether the receiver is `Greater`.
        zfn IsGreater<Self>: TBool::Value {
            use TOrdering::intro::*;
            use TBool::intro::*;
            match Self {
                Less => False,
                Equal => False,
                Greater => True,
            }
        }

        /// The receiver with `Less` and `Greater` exchanged.
        zfn Reverse<Self>: TOrdering::Value {
            use TOrdering::intro::*;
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
        pub const fn to_ordering<O: TOrdering::Expr>() -> ::core::cmp::Ordering
        where
            Eval<O>: Reify,
        {
            <Eval<O> as Reify>::VALUE
        }
    }
}
