// T6 negative 2 — the ROGUE TMD impl (p16's neg-rogue-tmd capture, on the
// macro emission): a SECOND `TypeMotiveDomain` impl at Concat's Nil-keyed
// InputRec point, with a DIFFERENT TypeInd (RogueInd) → **E0119** (the
// overlap with Concat's own ctor-keyed TMD impl — the DETERMINISM pin:
// the emitted family computes by unique impl selection; FINDINGS §9:
// coherence = determinism). RogueInd is a fully-valid family member (its
// own kernel hook + List hook + decl-family impl), so the only error is
// the coherence conflict.
//
// The fixture declares its own List + ListBinOp decl + Concat (the
// emission references `crate::{Domain}`/`crate::{Decl}` — the convention
// places them at the user crate's root, here the fixture's) so that the
// rogue's Self type (`InputRec`) and trait are both LOCAL — a downstream
// fixture writing the rogue against the corpus's own Concat would hit the
// orphan rule (E0210) before coherence; the probe's single-crate capture
// is reproduced exactly this way.
#![allow(dead_code)]
#![allow(unused_imports)]

dtt_macros::dtt! {
    zenum List<U: Universe, T: Type<U>>: Type<U> {
        Nil<U, T>,
        Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
    }

    decl zfn ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    >: List::AsTrait<U = U, T = T>;

    zfn Concat: ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    > {
        match L1 as List::AsTrait<U = U, T = T> {
            List::Nil<U, T> => L2,
            List::Cons<Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>> =>
                List::Cons<U, T, Head, Concat::Apply<Tail, L2>>,
        }
    }
}

// ── THE ROGUE — a second TMD impl at Concat's Nil-keyed InputRec point,
//    with a DIFFERENT TypeInd → E0119. RogueInd is a fully-valid family
//    member first (kernel hook + List hook + decl-family impl), so the
//    only error is the coherence conflict. ──

pub struct RogueInd<U, T, L2>(core::marker::PhantomData<fn() -> (U, T, L2)>);
impl<U: dtt::Univ, T: dtt::Type<U>, L2: List::AsTrait<U = U, T = T>> dtt::TypeFamily
    for RogueInd<U, T, L2>
{
    type InU = U;
    type OutU = U;
}
impl<U: dtt::Univ, T: dtt::Type<U>, L2: List::AsTrait<U = U, T = T>>
    List::elim::TypeFamily<List::Nil<U, T>> for RogueInd<U, T, L2>
{
    type Type = List::AsType<U, T>;
}
impl<U: dtt::Univ, T: dtt::Type<U>, L2: List::AsTrait<U = U, T = T>>
    ListBinOp::TypeFamily<U, T, Concat::InputRec<List::Nil<U, T>, L2>> for RogueInd<U, T, L2>
{
    type Out = L2;
}

impl<U: dtt::Univ, T: dtt::Type<U>, L2: List::AsTrait<U = U, T = T>>
    ListBinOp::TypeMotiveDomain<U, T, Concat::M>
    for Concat::InputRec<List::Nil<U, T>, L2>
{
    type TypeInd = RogueInd<U, T, L2>;
}

fn main() {}