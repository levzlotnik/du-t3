//! Runtime `zstruct` dispatch and cross-module `zfn` calls inside `program!` (contains Bugs 3 & 6).

du_t3::setup!();
use crate::recursion::DoubleNat;
use du_t3::std::TNat;

du_t3::program! {
    /// Stateful runtime counter record with both dyn-compatible and by-value methods.
    zstruct Meter {
        fn reading(&self) -> usize;
        fn consume(self) -> usize;
    }

    /// Compute `(2 * A) + B` as a runtime `usize`.
    pub fn double_plus_usize<A: TNat::Value, B: TNat::Value>() -> usize
    where
        DoubleNat<A>: TNat::Value,
        TNat::Add<Eval<DoubleNat<A>>, B>: TNat::Value,
        Eval<TNat::Add<Eval<DoubleNat<A>>, B>>: TNat::Reify,
    {
        TNat::to_usize::<TNat::Add<Eval<DoubleNat<A>>, B>>()
    }
}

/// Concrete runtime meter storing a `usize`.
pub struct SimpleMeter(pub usize);

impl Meter::Interface for SimpleMeter {
    fn reading(&self) -> usize {
        self.0
    }

    fn consume(self) -> usize {
        self.0 * 10
    }
}

/// Read through `&dyn Meter::AsDynTrait`, then consume the `Meter::Data` by value.
pub fn read_and_consume(m: Meter::Data<SimpleMeter>) -> (usize, usize) {
    use Meter::AsDynTrait as _;
    let dyn_view: &dyn Meter::AsDynTrait = &m;
    let r = dyn_view.reading();
    let final_val = m.consume();
    (r, final_val)
}
