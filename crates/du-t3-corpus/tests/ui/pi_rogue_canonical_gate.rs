//! Cross-crate Pi closure / sealing: attempting to forge `TFn::Gate` (required
//! by `TFn::Canonical`) on a rogue type outside `TFn` fails with `E0277`
//! because `formation::seal::Sealed` is private.
//! EXPECT_ERROR: E0277
//! EXPECT_SUBSTRING: Sealed

use du_t3::std::TFn;

pub struct RoguePi;

impl TFn::Gate for RoguePi {}
