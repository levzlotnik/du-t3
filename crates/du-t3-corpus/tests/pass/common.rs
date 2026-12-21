//! Shared downstream `program!` blocks, type aliases, witnesses, and helpers
//! for the passing corpus integration test suite.

du_t3::setup!();
use du_t3_corpus::*;

du_t3::program! {
    /// A two-element Boolean domain local to this test crate.
    zenum Bool {
        Tt,
        Ff,
    }

    impl Bool {
        /// Negation on the receiver.
        zfn Not<Self>: Bool::Value {
            use Bool::intro::*;
            match Self {
                Tt => Ff,
                Ff => Tt,
            }
        }

        /// Conjunction with the receiver as the left operand.
        zfn And<Self, Other: Bool::Value>: Bool::Value {
            use Bool::intro::*;
            match Self {
                Ff => Ff,
                Tt => Other,
            }
        }

        /// Literal macro exported from a test-crate domain.
        pub macro_rules! tt {
            () => { Bool::Tt };
        }

        /// The name of the true constructor.
        pub const TT_NAME: &'static str = "Tt";
    }

    /// A second `impl` block for the same domain, merged in declaration order.
    impl Bool {
        /// Disjunction with the receiver as the left operand.
        zfn Or<Self, Other: Bool::Value>: Bool::Value {
            match Self {
                Bool::Tt => Bool::Tt,
                Bool::Ff => Other,
            }
        }

        /// Only callable on `Tt`: an explicit receiver bound replaces the
        /// default one, so it spells out the value judgement itself.
        zfn OnlyTrue<Self: Bool::Value + IsDefEq<Bool::Tt>>: Bool::Value {
            Self
        }

        /// A compound receiver bound with an inferred `match Self`.
        zfn OnlyTrueNot<Self: Bool::Value + OfType<Bool::AsType>>: Bool::Value {
            match Self {
                Bool::Tt => Bool::Ff,
                Bool::Ff => Bool::Tt,
            }
        }
    }

    /// A GADT indexed by an ATB-bound `Type`, whose payload is checked at the
    /// `Nat` type former the index is fixed to.
    zenum TypedBox: <T: Type> -> Type {
        Of<X: OfType<Nat::AsType>> => TypedBox::Value<T = Nat::AsType>,
    }

    /// Reads a `TypedBox`: the arm field `X: Nat::Value` narrows against the
    /// ATB-bound `T = Nat::AsType`, so the witness restates `OfType<Nat::AsType>`.
    zfn TypedBoxTag<O: TypedBox::Value<T = Nat::AsType>>: Bool::Value {
        use TypedBox::intro::*;
        match O as TypedBox::Value<T: Type = Nat::AsType> {
            Of<X: Nat::Value> => Bool::Tt,
        }
    }
}

pub type Zero = Nat::Zero;
pub type One = Nat::Succ<Zero>;
pub type Two = Nat::Succ<One>;
pub type Three = Nat::Succ<Two>;
pub type Four = Nat::Succ<Three>;
pub type Five = Nat::Succ<Four>;
pub type Six = Nat::Succ<Five>;
pub type Eight = Nat::Succ<Nat::Succ<Six>>;
pub type Ten = Nat::Succ<Nat::Succ<Eight>>;

pub type NilNat = List::Nil<Nat::AsType>;
pub type List1 = List::Cons<Nat::AsType, One, NilNat>;
pub type List2 = List::Cons<Nat::AsType, Two, NilNat>;
pub type List12 = List::Cons<Nat::AsType, One, List2>;
pub type List34 = List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Four, NilNat>>;
pub type List1234 = List::Cons<
    Nat::AsType,
    One,
    List::Cons<
        Nat::AsType,
        Two,
        List::Cons<Nat::AsType, Three, List::Cons<Nat::AsType, Four, NilNat>>,
    >,
>;
pub type List012 = List::Cons<Nat::AsType, Zero, List12>;
pub type List024 = List::Cons<
    Nat::AsType,
    Zero,
    List::Cons<Nat::AsType, Two, List::Cons<Nat::AsType, Four, NilNat>>,
>;

pub type VNilNat = du_t3_corpus::Vec::VNil<Nat::AsType>;
pub type Vec1 = du_t3_corpus::Vec::VCons<Nat::AsType, One, VNilNat>;
pub type Vec2 = du_t3_corpus::Vec::VCons<Nat::AsType, Two, VNilNat>;
pub type Vec12 = du_t3_corpus::Vec::VCons<Nat::AsType, One, Vec2>;
pub type Vec34 = du_t3_corpus::Vec::VCons<
    Nat::AsType,
    Three,
    du_t3_corpus::Vec::VCons<Nat::AsType, Four, VNilNat>,
>;
pub type Vec1234 = du_t3_corpus::Vec::VCons<
    Nat::AsType,
    One,
    du_t3_corpus::Vec::VCons<
        Nat::AsType,
        Two,
        du_t3_corpus::Vec::VCons<
            Nat::AsType,
            Three,
            du_t3_corpus::Vec::VCons<Nat::AsType, Four, VNilNat>,
        >,
    >,
>;
pub type Vec012 = du_t3_corpus::Vec::VCons<Nat::AsType, Zero, Vec12>;
pub type Vec024 = du_t3_corpus::Vec::VCons<
    Nat::AsType,
    Zero,
    du_t3_corpus::Vec::VCons<
        Nat::AsType,
        Two,
        du_t3_corpus::Vec::VCons<Nat::AsType, Four, VNilNat>,
    >,
>;

/// A concrete `Pair<Nat, List<Nat>>` interface witness.
pub struct MyPairWitness;
impl Pair::Interface<Nat::AsType, List::AsType<Nat::AsType>> for MyPairWitness {
    type Fst = One;
    type Snd = List012;
}
pub type MyPair = Pair::Data<Nat::AsType, List::AsType<Nat::AsType>, MyPairWitness>;

/// A `Pair<Nat, Nat>` stored inside a `List`.
pub struct NatPairWitness;
impl Pair::Interface<Nat::AsType, Nat::AsType> for NatPairWitness {
    type Fst = One;
    type Snd = Two;
}
pub type NatPair = Pair::Data<Nat::AsType, Nat::AsType, NatPairWitness>;
pub type PairList = List::Cons<
    Pair::AsType<Nat::AsType, Nat::AsType>,
    NatPair,
    List::Nil<Pair::AsType<Nat::AsType, Nat::AsType>>,
>;

/// Definitional equality assertion helper.
pub fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}
