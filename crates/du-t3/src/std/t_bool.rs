//! `TBool`: the two-element domain of type-level booleans, with the logical
//! connectives and the type-level conditional `If`.

use du_t3_core::prelude::*;

du_t3_macros::program! {
    /// Type-level booleans.
    zenum TBool {
        True,
        False,
    }

    impl zenum TBool {
        /// Negation of the receiver.
        zfn Not<Self>: TBool::Value {
            use TBool::intro::*;
            match Self {
                True => False,
                False => True,
            }
        }

        /// Conjunction with the receiver as the left operand.
        zfn And<Self, Other: TBool::Value>: TBool::Value {
            use TBool::intro::*;
            match Self {
                False => False,
                True => Other,
            }
        }

        /// Disjunction with the receiver as the left operand.
        zfn Or<Self, Other: TBool::Value>: TBool::Value {
            use TBool::intro::*;
            match Self {
                True => True,
                False => Other,
            }
        }

        /// Exclusive-or with the receiver as the left operand.
        zfn Xor<Self, Other: TBool::Value>: TBool::Value {
            use TBool::intro::*;
            match Self {
                True => TBool::Not<Other>,
                False => Other,
            }
        }

        /// Boolean equality (`True` iff both operands match).
        zfn EqBool<Self, Other: TBool::Value>: TBool::Value {
            use TBool::intro::*;
            match Self {
                True => Other,
                False => TBool::Not<Other>,
            }
        }

        /// The type-level conditional: `Then` when the receiver is `True`,
        /// `Else` when it is `False`. Both branches check against the same
        /// type `T`, and so does the result.
        zfn If<T: Type, Self, Then: OfType<T>, Else: OfType<T>>: OfType<T> {
            use TBool::intro::*;
            match Self {
                True => Then,
                False => Else,
            }
        }

        /// Large elimination on the receiver: the type `Then` or `Else`
        /// itself, so a `TBool` can select between two types.
        zfn IfType<Self, Then: Type, Else: Type>: Type {
            use TBool::intro::*;
            match Self {
                True => Then,
                False => Else,
            }
        }

        /// Runtime reification of a type-level boolean.
        pub trait Reify {
            /// The boolean's value.
            const VALUE: bool;
        }

        impl Reify for True {
            const VALUE: bool = true;
        }

        impl Reify for False {
            const VALUE: bool = false;
        }

        /// Reifies `B` as a `bool` at compile time.
        pub const fn to_bool<B: TBool::Expr>() -> bool
        where
            Eval<B>: Reify,
        {
            <Eval<B> as Reify>::VALUE
        }
    }
}
