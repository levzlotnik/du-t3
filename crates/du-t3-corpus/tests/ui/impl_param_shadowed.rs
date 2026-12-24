//! An associated `zfn` parameter that redeclares an `impl` parameter is
//! rejected: the `impl` parameters are already prepended to its telescope.
//! EXPECT_SUBSTRING: redeclares the parameter of the same name on `impl`

du_t3::setup!();

du_t3::program! {
    zenum Wrap<T: Type> {
        Pure<T>,
    }

    impl<T: Type> zenum Wrap<T> {
        zfn Identity<T: Type, Self>: Wrap::Value<T> {
            Self
        }
    }
}
