//! Runtime `zstruct` dispatch and cross-module `zfn` calls.

du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    use crate::recursion::DoubleNat is zfn;
    extern TNat::Add is zfn;

    /// Stateful runtime counter record with both dyn-compatible and by-value methods.
    zstruct Meter {
        fn reading(&self) -> usize;
        fn consume(self) -> usize;
    }

    /// Return zero only when `N` is definitionally zero.
    pub fn only_zero<N: TNat::Value>() -> usize
    where
        N: IsDefEq<TNat::Zero>,
        Eval<N>: TNat::Reify,
    {
        TNat::to_usize::<N>()
    }

    /// Compute `(2 * A) + B` as a runtime `usize`.
    pub fn double_plus_usize<
        A: TNat::Value,
        B: TNat::Value,
        Out: TNat::Value,
    >() -> usize
    where
        DoubleNat<A>: TNat::Value,
        TNat::Add<Eval<DoubleNat<A>>, B>: TNat::Value,
        Eval<Out> = TNat::Add<Eval<DoubleNat<A>>, B>,
        Eval<Out>: TNat::Reify,
    {
        TNat::to_usize::<Out>()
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