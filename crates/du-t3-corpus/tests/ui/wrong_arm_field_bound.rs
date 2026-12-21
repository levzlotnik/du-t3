//! Wrong field bound in a match arm: binding `Head: Nat::Value` when
//! matching on polymorphic `List::Value<T>` fails on the `Matcher` GAT bound
//! with `E0271` and `E0277`.
//! EXPECT_ERROR: E0271
//! EXPECT_ERROR: E0277

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zfn BadFieldBound<T: Type, L: List::Value<T>>: List::Value<T> {
        use List::intro::*;
        match L as List::Value<T> {
            Nil<T> => Nil<T>,
            Cons<T, Head: Nat::Value, Tail: List::Value<T>> => Tail,
        }
    }
}
