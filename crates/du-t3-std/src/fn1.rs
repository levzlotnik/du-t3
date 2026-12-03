//! `Fn1`: the one signature shared by every `Map` operation of the library.

use du_t3_core::prelude::*;

du_t3_macros::program! {
    /// Unary type-level functions from `A` to `B`: applied to an `X` that
    /// checks against `A`, a `Fn1<A, B>` term produces a result checking
    /// against `B`. `Option::Map`, `Result::Map`, `Result::MapErr`,
    /// `List::Map`, and `Vec::Map` all take their function at this signature.
    decl zfn Fn1<A: Type, B: Type, X: TypeCheck<A>>: TypeCheck<B>;
}
