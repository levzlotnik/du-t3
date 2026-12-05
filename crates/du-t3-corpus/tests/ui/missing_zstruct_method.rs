//! Missing `&self` method on a `zstruct` carrier witness: omitting the required
//! `bump` method fails with `E0046` on the emitted `Interface` impl.
//! EXPECT_ERROR: E0046
//! EXPECT_SUBSTRING: missing: `bump`

du_t3::setup!();
use du_t3_corpus::Handler;

struct Incomplete;

impl Handler::Interface for Incomplete {
    const ID: usize = 0;

    fn kind() -> &'static str {
        "incomplete"
    }

    fn consume(self) -> usize {
        0
    }
}
