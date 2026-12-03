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
    }
}
