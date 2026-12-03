//! A constructor argument with an empty bound (`Head:` followed by `,`) is
//! rejected at parse time with a spanned `compile_error!`, so no dangling
//! bound can reach the constructor or its `Matcher` arm.
//! EXPECT_SUBSTRING: expected bound after `:` in argument

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    zenum BadList<T: Type> {
        Nil<T>,
        Cons<T, Head:, Tail: BadList::AsTrait<T>>,
    }
}
