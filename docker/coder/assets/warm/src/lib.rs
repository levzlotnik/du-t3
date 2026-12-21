//! Minimal warm-build crate used to seed `/opt/cargo-home-seed` and
//! `/opt/cargo-target-seed` during the `du-t3-coder` image build.

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Identity function on type-level Peano naturals.
    zfn Id<N: TNat::AsTrait>: TNat::AsTrait { N }
}
