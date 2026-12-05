//! A generic record method and a by-value `self` method are not part of the
//! auto-emitted object-safe `AsDynTrait`, so calling either on
//! `&dyn Handler::AsDynTrait` fails with `E0599`.
//! EXPECT_ERROR: E0599
//! EXPECT_SUBSTRING: no method named `tagged`
//! EXPECT_SUBSTRING: no method named `consume`

du_t3::setup!();
use du_t3_corpus::Handler;

struct Counter;

impl Handler::Interface for Counter {
    const ID: usize = 0;

    fn kind() -> &'static str {
        "counter"
    }

    fn bump(&mut self, _by: usize) -> usize {
        0
    }

    fn consume(self) -> usize {
        0
    }
}

fn use_dyn(h: &dyn Handler::AsDynTrait) {
    h.tagged::<u8>();
    h.consume();
}
