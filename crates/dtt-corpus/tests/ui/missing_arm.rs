// T6 negative 1 — the MATCH EXHAUSTIVENESS witness (p16's neg-missing-arm
// capture, on the macro emission): the macro mirrors the arms into the
// scrutinee motive's GATs, so a DELIBERATELY MISSING arm detonates E0046
// at the emitted CapMotive impl (the rework's "ensure the match is
// exhaustive", machine-checked at the motive — p13's verdict, re-checked
// on the p16 shape). The fixture declares its own List + ListBinOp decl
// (the emission references `crate::{Domain}`/`crate::{Decl}` — the
// convention places them at the user crate's root, here the fixture's).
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

    // the CONS ARM IS MISSING — the emitted CapMotive implements only the
    // Nil GAT → E0046 (missing `Cons`) at the motive impl below.
    zfn ConcatMissing: ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    > {
        match L1 as List::AsTrait<U = U, T = T> {
            List::Nil<U, T> => L2,
        }
    }
}

fn main() {}