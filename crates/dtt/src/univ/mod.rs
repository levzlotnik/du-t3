// The kernel's `univ` module — the judgement machinery of the Rust-as-DTT
// emulation, ported verbatim (spellings unchanged) from `tmp/probe-16/base.rs`
// and reorganized per `full_project.md` §`dtt`: the level algebra
// (`LSucc`/`LMax`, the seals' blanket, `Max`/`Succ`, `OfTerm`/`OfType`) lives in
// `algebra`; everything else stays here. The p16 rulings this module encodes
// (FINDINGS §1):
//   - `Univ` is sealed: `U` ranges over {L0, L1, L2} exactly.
//   - `LSucc` has NO impl for `L2` — the Girard cap (prevention by
//     unprovability; the `LSucc` analog of the LMax reflexive blanket must
//     NOT be added — it would break the cap).
//   - `LMax` carries the reflexive blanket `impl<U: Univ> LMax<U> for U`
//     (idempotence, a ⊔ a = a) — load-bearing: raw macro-emitted folds
//     normalize at abstract points to `U: LMax<U>`, which only the blanket
//     discharges.
//   - `PropFamily` has NO output ATB — the no-large-elimination guard is by
//     construction (p11).

pub mod algebra;
pub use algebra::{LMax, LSucc, Max, OfTerm, OfType, Succ};

mod seal {
    pub trait SealUniv {}
    pub trait SealedLMax {} // [p16] minted — the p15 baseline had no LMax seal (FINDINGS §1)
}
pub trait Univ: seal::SealUniv {}
impl seal::SealUniv for L0 {}
impl seal::SealUniv for L1 {}
impl seal::SealUniv for L2 {}
pub struct L0;
pub struct L1;
pub struct L2;
impl Univ for L0 {}
impl Univ for L1 {}
impl Univ for L2 {}
pub trait Type<W: Univ> {}
pub trait InferUniv { type Univ: Univ; }
pub trait InferType {
    type Univ: Univ;
    type Type: Type<Self::Univ>;
}
pub trait TypeCheck<Ty>: InferType<Type = Ty> {}
impl<T: InferType> TypeCheck<<T as InferType>::Type> for T {}
pub trait Prop {}
pub trait InferProp { type Prop: Prop; }
pub trait PropCheck<P>: InferProp<Prop = P> {}
impl<P: InferProp> PropCheck<<P as InferProp>::Prop> for P {}
pub trait TypeFamily { type InU: Univ; type OutU: Univ; }
pub trait PropFamily { type InU: Univ; }
pub trait Assert<T> {}
impl<T> Assert<T> for T {}
