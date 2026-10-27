// T6 negative — **LAW 18's regression fixture** (p16's spelling1 capture,
// ported to the corpus): the per-point eliminator membership as a TRAIT
// WHERE-CLAUSE (`where TypeInd<.., Self>: TypeFamily<.., Self>`) instead of
// the ATB (`type TypeInd: TypeFamily<.., Self>` — the emitted spelling).
// Trait where-clauses are OBLIGATIONS on impls, never implied bounds, so
// the Interface's `Compute` GAT value — the projection over TypeInd —
// does not elaborate at the ABSTRACT GAT param → **E0277** at exactly that
// value. Everything else (the ctor-keyed TypeInd family impls, the
// ctor-keyed TMD impls) compiles — their where-clause obligations
// discharge via the ctor-keyed impls. The emitted spelling-2 form is
// clean (the corpus's ListBinOp/Concat); this fixture pins the refuted
// alternative (FINDINGS §7e spelling-1, §9 law 18).
#![allow(dead_code)]
#![allow(unused_imports)]

use dtt_corpus::List;

// ── the SPELLING-1 decl (hand-written — the membership is assumed at a trait
//    where-clause; the decl-emitted TypeInd replaces the record's ATB) ──
mod ListBinOpS1 {
    use core::marker::PhantomData;
    use dtt::{Type, TypeCheck, Univ};
    use dtt_corpus::List;

    pub trait TypeMotive {}

    // the decl-emitted eliminator struct (spelling 1's computation carrier):
    pub struct TypeInd<
        U: Univ,
        T: Type<U>,
        M: TypeMotive,
        Input: formation::Domain<U, T>,
    >(
        PhantomData<fn() -> (U, T, M, Input)>,
    );

    pub trait TypeFamily<U: Univ, T: Type<U>, Input: formation::Domain<U, T>> {
        type Out: List::AsTrait<U = U, T = T>;
    }

    // SPELLING 1: the per-point eliminator membership as a TRAIT
    // WHERE-CLAUSE — an obligation at impl sites, NOT an implied bound
    // (the + Sized is the same forced amendment as spelling 2 — law 19):
    pub trait TypeMotiveDomain<U: Univ, T: Type<U>, M: TypeMotive>:
        formation::Domain<U, T> + Sized
    where
        TypeInd<U, T, M, Self>: TypeFamily<U, T, Self>,
    {
    }

    pub mod formation {
        use dtt::{Type, Univ};
        use dtt_corpus::List;

        pub trait Domain<U: Univ, T: Type<U>> {
            type L1: List::AsTrait<U = U, T = T>;
            type L2: List::AsTrait<U = U, T = T>;
        }
    }

    pub trait Interface {
        type U: Univ;
        type T: Type<Self::U>;
        type M: TypeMotive;
        type Compute<Input: TypeMotiveDomain<Self::U, Self::T, Self::M>>:
            List::AsTrait<U = Self::U, T = Self::T>;
    }
}

// ── the SPELLING-1 Concat wiring: everything here COMPILES (the
//    where-clause obligations discharge via the ctor-keyed impls) — the
//    detonation is at Body's Compute below. ──
mod ConcatS1 {
    use core::marker::PhantomData;
    use dtt::{Type, TypeCheck, Univ};
    use dtt_corpus::List;
    use crate::ListBinOpS1;

    pub struct M;
    impl ListBinOpS1::TypeMotive for M {}

    pub struct InputRec<L1, L2>(PhantomData<fn() -> (L1, L2)>);
    impl<U: Univ, T: Type<U>, L1: List::AsTrait<U = U, T = T>, L2: List::AsTrait<U = U, T = T>>
        ListBinOpS1::formation::Domain<U, T> for InputRec<L1, L2>
    {
        type L1 = L1;
        type L2 = L2;
    }

    // ctor-keyed family impls for TypeInd (the RHS lives HERE — the arms):
    impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
        ListBinOpS1::TypeFamily<U, T, InputRec<List::Nil<U, T>, L2>>
        for ListBinOpS1::TypeInd<U, T, M, InputRec<List::Nil<U, T>, L2>>
    {
        type Out = L2;
    }
    impl<
        U: Univ,
        T: Type<U>,
        L2: List::AsTrait<U = U, T = T>,
        Head: TypeCheck<T>,
        Tail: List::AsTrait<U = U, T = T>,
    >
        ListBinOpS1::TypeFamily<U, T, InputRec<List::Cons<U, T, Head, Tail>, L2>>
        for ListBinOpS1::TypeInd<U, T, M, InputRec<List::Cons<U, T, Head, Tail>, L2>>
    where
        // the recursion clause (the p07/p08 absorber):
        ListBinOpS1::TypeInd<U, T, M, InputRec<Tail, L2>>:
            ListBinOpS1::TypeFamily<U, T, InputRec<Tail, L2>>,
    {
        type Out = List::Cons<
            U,
            T,
            Head,
            <ListBinOpS1::TypeInd<U, T, M, InputRec<Tail, L2>>
                as ListBinOpS1::TypeFamily<U, T, InputRec<Tail, L2>>>::Out,
        >;
    }

    // ctor-keyed TMD impls — the where-clause obligations discharge via
    // the family impls above:
    impl<U: Univ, T: Type<U>, L2: List::AsTrait<U = U, T = T>>
        ListBinOpS1::TypeMotiveDomain<U, T, M> for InputRec<List::Nil<U, T>, L2>
    {
    }
    impl<
        U: Univ,
        T: Type<U>,
        L2: List::AsTrait<U = U, T = T>,
        Head: TypeCheck<T>,
        Tail: List::AsTrait<U = U, T = T>,
    >
        ListBinOpS1::TypeMotiveDomain<U, T, M>
        for InputRec<List::Cons<U, T, Head, Tail>, L2>
    where
        ListBinOpS1::TypeInd<U, T, M, InputRec<Tail, L2>>:
            ListBinOpS1::TypeFamily<U, T, InputRec<Tail, L2>>,
    {
    }

    // ── the subscription — THE DETONATION SITE (law 18): the where-clause
    //    on TMD is NOT an implied bound — at the abstract GAT param Input,
    //    `TypeInd<.., Input>: TypeFamily<.., Input>` is not provable from
    //    `Input: TMD<..>` → E0277 HERE. ──
    pub struct Body<U: Univ, T: Type<U>>(PhantomData<fn() -> (U, T)>);
    impl<U: Univ, T: Type<U>> ListBinOpS1::Interface for Body<U, T> {
        type U = U;
        type T = T;
        type M = M;
        type Compute<Input: ListBinOpS1::TypeMotiveDomain<U, T, M>> =
            <ListBinOpS1::TypeInd<U, T, M, Input>
                as ListBinOpS1::TypeFamily<U, T, Input>>::Out;
    }
}

fn main() {}