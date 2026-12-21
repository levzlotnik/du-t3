//! `TFn`: the unary function Pi signature shared by `Map` operations in
//! `du_t3::std` (`TOption::Map`, `TResult::Map`, `TResult::MapErr`,
//! `TList::Map`, and `TVec::Map`).

use du_t3_core::prelude::*;

du_t3_macros::program! {
    /// Unary type-level functions from `A` to `B`.
    decl zfn TFn { A: Type, B: Type } <X: OfType<A>> -> OfType<B>;
}
