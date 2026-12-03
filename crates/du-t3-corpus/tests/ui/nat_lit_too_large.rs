//! `Nat::lit!(n)` rejects values beyond the supported maximum with a
//! spanned `compile_error!`.
//! EXPECT_SUBSTRING: is too large; the supported maximum is `256`

du_t3::setup!();
use du_t3_corpus::Nat;

type Huge = Nat::lit!(257);
