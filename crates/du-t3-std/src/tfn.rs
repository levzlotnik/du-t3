//! `TFn`: the one signature shared by every `Map` operation of the library.

use du_t3_core::prelude::*;

du_t3_macros::program! {
    /// Unary type-level functions from `A` to `B`: applied to an `X` that
    /// checks against `A`, a `TFn<A, B>` term produces a result checking
    /// against `B`. `TOption::Map`, `TResult::Map`, `TResult::MapErr`,
    /// `TList::Map`, and `TVec::Map` all take their function at this signature.
    decl zfn TFn<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;
}
