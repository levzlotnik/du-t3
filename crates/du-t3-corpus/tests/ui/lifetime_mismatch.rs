//! A lifetime-parameterized `zstruct` carrier must be instantiated with a
//! borrow that satisfies its lifetime argument: passing a short-lived borrow
//! where `'static` is required fails cleanly.
//! EXPECT_ERROR: E0521
//! EXPECT_SUBSTRING: must outlive `'static`

du_t3::setup!();
use du_t3_corpus::Borrowed;

struct StrRef<'a>(&'a str);

impl<'a> Borrowed::Interface<'a> for StrRef<'a> {
    fn get(&self) -> &'a str {
        self.0
    }
}

fn needs_static(_: Borrowed::Data<'static, StrRef<'static>>) {}

fn short(s: &str) {
    needs_static(Borrowed::Data::new(StrRef(s)));
}
