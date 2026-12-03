//! `match V` on an indexed variable inherits its parameter bound's index
//! binding verbatim. A binding written without `: Bound` bounds nothing: the
//! exhaustiveness witness declares its motive parameter unbounded, and
//! `Vec::Motive`'s own `type N: Nat::AsTrait` is what checks it — here with
//! `E0277`, since the inherited `N = Nat::Succ<K>` carries no bound (supplying
//! it needs the explicit form, `match V as Vec::AsTrait<T, N: Nat::AsTrait =
//! Nat::Succ<K>>`). Independently, each arm must be well-typed at the
//! scrutinee's concrete index, which neither arm can be shown to be (`VNil`
//! has index `Zero`, and `VCons`'s tail index is not `K`), so the clauses fail
//! with `E0271`.
//! EXPECT_ERROR: E0271
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn TailOfNonEmpty<
        T: Type,
        K: Nat::AsTrait,
        V: du_t3_corpus::Vec::AsTrait<T, N = Nat::Succ<K>>,
    >: Nat::AsTrait {
        use super::Vec::intro::*;
        match V {
            VNil<T> => Nat::Zero,
            VCons<T, Head: TypeCheck<T>, Tail: du_t3_corpus::Vec::AsTrait<T>> => Nat::Succ<K>,
        }
    }
}
