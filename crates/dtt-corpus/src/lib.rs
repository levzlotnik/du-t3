//! `dtt-corpus` — the corpus: the validated definitions as `dtt!` use
//! cases, the compile-time teeth, and the trybuild negative suite.
//!
//! `#![allow(type_alias_bounds)]`: the emission's GAT projection aliases
//! carry their GAT-argument bounds verbatim from the golden (probe-10
//! pos.rs:679 `pub type MethodAsGAT<D, X: crate::XTrait> = ..`) — alias
//! bounds are decorative and rustc warns (`type_alias_bounds`, FINDINGS
//! §9.4); the golden's shape wins over the lint.
//!
//! `#![allow(non_camel_case_types)]`: the `IH_{arg}` inductive-hypothesis
//! params and the `H_Eq`-style hypothesis names are the probes' fixed
//! spellings (`IH_N` — p13:582, `IH_Tail` — p16:168; the convention's
//! `minted::IH`); the golden's names win over the lint.

#![allow(type_alias_bounds)]
#![allow(non_camel_case_types)]

//! T3 populates the first use case — **the Schema zstruct**, the probe-10
//! fixture (`tmp/probe-10/pos.rs`, the hand-validated emission the macro
//! ports verbatim in shape):
//!
//! - the support traits, ported from the probe (`Entity`, `Sense`,
//!   `Container<V>`, `Generator<E, V, C>`, `XTrait`, `RetType<V>`) with the
//!   concrete fixtures `E0`/`V0`/`C0`/`G0`/`X0`/`R0<X>`;
//! - the `dtt!` block — the Schema surface (the design doc's worked
//!   example, adapted to the probe's trait spellings), emitting
//!   `Schema::{formation, intro, elim}` + the mod-root projections;
//! - the downstream instance `MySchema` — membership through
//!   `Schema::Interface` (open membership: any downstream impl);
//! - the teeth — probe-10's acceptance battery, led by the
//!   **index-recoverability tooth**:
//!   `Schema::Data<MySchema>: dtt::TypeCheck<Schema::AsType<E0, V0>>`.

// ── the probe-10 fixture traits (pos.rs:584-594), at the crate root ──
// (the emission's user-trait paths are `crate::…` — the convention places
// the dtt! invocation and the traits it names at the user crate's root.)

pub trait Entity {}
pub trait Sense {}
pub trait Container<V> {}
pub trait Generator<E, V, C> {}
pub trait XTrait {}
pub trait RetType<V> {}

pub struct E0;
impl Entity for E0 {}
pub struct V0;
impl Sense for V0 {}
pub struct C0;
impl Container<V0> for C0 {}
pub struct G0;
impl Generator<E0, V0, C0> for G0 {}
pub struct X0;
impl XTrait for X0 {}

// ── the use case: the Schema surface ──
//
// The design docs' worked example (dtt_design.md §zstruct / the rework),
// at the probe's trait spellings: the coords are `E: Entity + ?Sized, V:
// Sense` (the `?Sized` is legal surface — the emission drops it per p10
// law 14), the members a field chain, an assoc const typed by a `Self`
// ATB, a fn, and a method-as-GAT whose bound is an ATB mention (p10 law 7
// — bare `RetType<Self>` is the refuted form).

dtt_macros::dtt! {
    zstruct Schema<E: Entity + ?Sized, V: Sense>: Type<L0> {
        type Container: Container<V>;
        type Generator: Generator<E, V, Self::Container>;
        const GENERATOR: Self::Generator;
        fn describe() -> String;
        type MethodAsGAT<X: XTrait>: RetType<Self::V>;
    }
}

// ── the downstream instance (pos.rs:684-696) ──

/// The GAT witness: `R0<X>: RetType<V0>` for every `X: XTrait`.
pub struct R0<X>(core::marker::PhantomData<X>);
impl<X: XTrait> RetType<V0> for R0<X> {}

pub struct MySchema;
impl Schema::Interface for MySchema {
    type E = E0;
    type V = V0;
    type Container = C0;
    type Generator = G0;
    const GENERATOR: G0 = G0;
    fn describe() -> String {
        String::new()
    }
    type MethodAsGAT<X: XTrait> = R0<X>;
}

// ── the teeth (probe-10's acceptance battery, pos.rs:698-726) ──
//
// Non-generic fns' where-clauses are checked at definition — these are
// compile-time assertions; the negative half (the p10 negatives: `?Sized`
// breaking the carrier, missing Data implants) joins with the trybuild
// suite in a later task.

// The teeth fns are compile-time assertions (never called — dead_code).
#[allow(dead_code)]
const _: () = {
    // THE index-recoverability tooth (the spec's acceptance): the carrier
    // of the downstream instance sits at the type former's index.
    fn index_recoverability()
    where
        Schema::Data<MySchema>: dtt::TypeCheck<Schema::AsType<E0, V0>>,
    {
    }

    // membership (open, through the Interface):
    fn t_member() where Schema::Data<MySchema>: Schema::AsTrait {}
    // the InferType index agrees with the AsType carrier:
    fn t_infer()
    where
        <Schema::Data<MySchema> as dtt::InferType>::Type: dtt::Assert<Schema::AsType<E0, V0>>,
    {
    }
    // projections normalize:
    fn t_proj_e()
    where
        <Schema::Data<MySchema> as Schema::AsTrait>::E: dtt::Assert<E0>,
    {
    }
    fn t_proj_container()
    where
        <Schema::Data<MySchema> as Schema::AsTrait>::Container: dtt::Assert<C0>,
    {
    }
    fn t_proj_generator()
    where
        <Schema::Data<MySchema> as Schema::AsTrait>::Generator: dtt::Assert<G0>,
    {
    }
    // mod-root aliases (coord-named, uniformly — the 2026-10-26 author
    // ruling; supersedes probe-10:676's `Entity<D>` anomaly):
    fn t_alias_e()
    where
        Schema::E<Schema::Data<MySchema>>: dtt::Assert<E0>,
    {
    }
    fn t_alias_v()
    where
        Schema::V<Schema::Data<MySchema>>: dtt::Assert<V0>,
    {
    }
    fn t_alias_container()
    where
        Schema::Container<Schema::Data<MySchema>>: dtt::Assert<C0>,
    {
    }
    fn t_alias_gat()
    where
        Schema::MethodAsGAT<Schema::Data<MySchema>, X0>: dtt::Assert<R0<X0>>,
    {
    }
    // levels:
    fn t_level() where Schema::AsType<E0, V0>: dtt::Type<dtt::L0> {}
    fn t_univ_data()
    where
        <Schema::Data<MySchema> as dtt::InferType>::Univ: dtt::Assert<dtt::L0>,
    {
    }
    // value level (consts + fns, both access paths):
    fn t_values() {
        let _: G0 = <Schema::Data<MySchema> as Schema::AsTrait>::GENERATOR;
        let _: G0 = Schema::Data::<MySchema>::GENERATOR;
        let _: String = Schema::Data::<MySchema>::describe();
        let _: String = <Schema::Data<MySchema> as Schema::AsTrait>::describe();
        let _: String = Schema::describe::<Schema::Data<MySchema>>();
    }
    // abstract contract (openness — any downstream Interface):
    fn t_abstract_schema<I: Schema::Interface>() where Schema::Data<I>: Schema::AsTrait {}
    // elim hook bound mention:
    fn t_elim<P: Schema::AsTrait>() where P: Schema::TypeFamily<P> {}
};

#[cfg(test)]
mod tests {
    use super::*;

    /// The value-level surface forwards (probe-10's t_values, at runtime).
    #[test]
    fn values_forward() {
        let _: G0 = <Schema::Data<MySchema> as Schema::AsTrait>::GENERATOR;
        let _: G0 = Schema::Data::<MySchema>::GENERATOR;
        assert_eq!(Schema::Data::<MySchema>::describe(), "");
        assert_eq!(Schema::describe::<Schema::Data<MySchema>>(), "");
    }

    /// `dtt::Assert<X>` on a projection — the normalization tooth at test
    /// time.
    #[test]
    fn projections_normalize() {
        fn check()
        where
            Schema::Data<MySchema>: dtt::TypeCheck<Schema::AsType<E0, V0>>,
        {
        }
        check();
    }

    /// The zenum teeth at runtime — the motive routing computes (the
    /// p13/p15 downstream patterns, at test time).
    #[test]
    fn motive_routing_computes() {
        fn type_routing()
        where
            <Nat::TypeInd<ConstM, N2> as Nat::TypeFamily<N2>>::Type: dtt::Assert<Nat::AsType>,
        {
        }
        type_routing();

        fn prop_iota()
        where
            <Nat::PropInd<PropM, Nat::Zero> as Nat::PropFamily<Nat::Zero>>::Prop:
                dtt::Assert<P0>,
        {
        }
        prop_iota();
    }
}

// ══════════════════════════════════════════════════════════════════════════
// T4 — the zenum use cases: List and Nat via the macro.
//
// The corpus's List/Nat come from `dtt!` now (the slice's point): the
// probe-07 golden shapes — formation (seal at the domain root, the plain
// `AsTrait: Gate`), intro (the Intro trait + per-ctor implants + the
// promotion blanket), the InferType policy (law 5 — see the [T4 E0210
// finding] in the teeth below: the p06 domain-wide blanket is
// orphan-blocked in the user crate, so BOTH domains take the p07 Nat
// form, per-ctor implants), and the elim/conv motive machinery (p16's
// hooks + p13's fixes).
//
// Both nodes in ONE block: the block-level law-5 pass sees them together
// (two domain-wide blankets would be the spanned emission error; per-ctor
// implant sets always coexist).
// ══════════════════════════════════════════════════════════════════════════

dtt_macros::dtt! {
    zenum List<U: Universe, T: Type<U>>: Type<U> {
        Nil<U, T>,
        Cons<U, T, Head: TypeCheck<T>, Tail: List::AsTrait<U = U, T = T>>,
    }

    zenum Nat: Type<L1> {
        Zero,
        Succ<N: Nat::AsTrait>,
    }
}

// ── the fixtures (probe-07's, verbatim) ──

pub struct TInt;
impl dtt::Type<dtt::L0> for TInt {}
pub struct I3;
impl dtt::InferType for I3 {
    type Univ = dtt::L0;
    type Type = TInt;
}

pub type TNil = List::Nil<dtt::L0, TInt>;
pub type TCons = List::Cons<dtt::L0, TInt, I3, List::Nil<dtt::L0, TInt>>;
pub type N2 = Nat::Succ<Nat::Succ<Nat::Zero>>;

// the L2-level base fixture (the cap-relocation tooth's, T5): a base type
// minted at L2 (as TInt is at L0) — strict levels bar cross-level nesting
// (p16's t-nesting), so L2-level witnesses are minted, not nested.
pub struct TE2;
impl dtt::Type<dtt::L2> for TE2 {}
pub type T_L2 = List::AsType<dtt::L2, TE2>;

// ── the downstream motive witnesses (the p13/p15 patterns) ──
//
// A type-valued constant motive over Nat: every fiber is `Nat::AsType`
// (itself a `Type<L1>` witness — the hook's `type Type: Type<OutU>`),
// with the Prop mirror (p15's t6 pattern). The `#[test]` reuses these.

pub struct ZeroH;
impl dtt::TypeFamily for ZeroH {
    type InU = dtt::L1;
    type OutU = dtt::L1;
}
impl Nat::TypeFamily<Nat::Zero> for ZeroH {
    type Type = Nat::AsType;
}

pub struct SuccH<N: Nat::AsTrait, IH_N: Nat::TypeFamily<N>>(core::marker::PhantomData<fn(N, IH_N)>);
impl<N: Nat::AsTrait, IH_N: Nat::TypeFamily<N>> dtt::TypeFamily for SuccH<N, IH_N> {
    type InU = dtt::L1;
    type OutU = dtt::L1;
}
impl<N: Nat::AsTrait, IH_N: Nat::TypeFamily<N>> Nat::TypeFamily<Nat::Succ<N>> for SuccH<N, IH_N> {
    type Type = Nat::AsType;
}

pub struct ConstM;
impl Nat::TypeMotive for ConstM {
    type Zero = ZeroH;
    type Succ<N: Nat::AsTrait, IH_N: Nat::TypeFamily<N>> = SuccH<N, IH_N>;
}

pub struct P0;
impl dtt::Prop for P0 {}

pub struct PropZeroH;
impl dtt::PropFamily for PropZeroH {
    type InU = dtt::L1;
}
impl Nat::PropFamily<Nat::Zero> for PropZeroH {
    type Prop = P0;
}

pub struct PropSuccH<N: Nat::AsTrait, IH_N: Nat::PropFamily<N>>(core::marker::PhantomData<fn(N, IH_N)>);
impl<N: Nat::AsTrait, IH_N: Nat::PropFamily<N>> dtt::PropFamily for PropSuccH<N, IH_N> {
    type InU = dtt::L1;
}
impl<N: Nat::AsTrait, IH_N: Nat::PropFamily<N>> Nat::PropFamily<Nat::Succ<N>>
    for PropSuccH<N, IH_N>
{
    type Prop = P0;
}

pub struct PropM;
impl Nat::PropMotive for PropM {
    type Zero = PropZeroH;
    type Succ<N: Nat::AsTrait, IH_N: Nat::PropFamily<N>> = PropSuccH<N, IH_N>;
}

// ── the teeth (probe-07's acceptance battery, led by the policy teeth) ──

// The teeth fns are compile-time assertions (never called — dead_code).
#[allow(dead_code)]
const _: () = {
    // ── List: the InferType DOMAIN-BLANKET positives (p06/p07) ──

    // concrete ctor points sit at the type former's index:
    fn q7_nil_check() where TNil: dtt::TypeCheck<List::AsType<dtt::L0, TInt>> {}
    fn q7_cons_check() where TCons: dtt::TypeCheck<List::AsType<dtt::L0, TInt>> {}
    fn q7_cons_t() where <TCons as List::AsTrait>::T: dtt::Assert<TInt> {}
    fn q7_cons_u() where <TCons as List::AsTrait>::U: dtt::Assert<dtt::L0> {}
    fn q7_astype_univ()
    where <List::AsType<dtt::L0, TInt> as dtt::InferUniv>::Univ: dtt::Assert<dtt::L0>
    {
    }

    // [T4 FINDING — post-split E0210] the p06 abstract-endpoint tooth
    // (`where L: dtt::TypeCheck<List::AsType<U, T>>` at an ABSTRACT
    // `L: List::AsTrait`) is **orphan-blocked** under the crate split:
    // the domain-wide blanket `impl<L: AsTrait> dtt::InferType for L`
    // that discharged it (probe-07:161) was legal only in the single-file
    // probes, where `InferType` was local; in the user crate a foreign
    // trait over a generic Self is E0210. The per-ctor implants discharge
    // every CONCRETE ctor point (the teeth above); an abstract consumer
    // carries the judgement bound explicitly — rustc's own suggested
    // spelling (probe-06's err-noblanket capture):
    fn q7_abstract_consumer<U: dtt::Univ, T: dtt::Type<U>, L>()
    where
        L: List::AsTrait<U = U, T = T>
            + dtt::InferType<Type = List::AsType<U, T>>,
    {
    }
    fn q7_abstract_member<L: List::AsTrait>() where <L as List::AsTrait>::U: dtt::Univ {}

    // the elim hook bound mention (p07:168's consumer form):
    fn q7_elim_hook<P: List::AsTrait>() where P: List::TypeFamily<P> {}
    fn q7_prop_hook<P: List::AsTrait>() where P: List::PropFamily<P> {}

    // ── Nat: the per-ctor-implant positives (ctor-point normalization) ──

    fn nat_zero_check() where Nat::Zero: dtt::TypeCheck<Nat::AsType> {}
    fn nat_two_check() where N2: dtt::TypeCheck<Nat::AsType> {}
    fn nat_univ() where <Nat::AsType as dtt::InferUniv>::Univ: dtt::Assert<dtt::L1> {}

    // ── the motive machinery teeth ──
    //
    // the conv routing computes through the recursion clause
    // (TypeInd<ConstM, N2> ↝ Nat::AsType — non-vacuous: a wrong fiber
    // would not normalize):
    fn motive_routing()
    where
        <Nat::TypeInd<ConstM, N2> as Nat::TypeFamily<N2>>::Type: dtt::Assert<Nat::AsType>,
    {
    }

    // the Prop iota fires (PropInd<PropM, Zero> ↝ P0):
    fn prop_iota()
    where
        <Nat::PropInd<PropM, Nat::Zero> as Nat::PropFamily<Nat::Zero>>::Prop: dtt::Assert<P0>,
    {
    }
};

// ══════════════════════════════════════════════════════════════════════════
// T5 — the decl zfn use case: ListBinOp via the macro.
//
// The coord-scheme Pi (probe-16's ListBinOp): universe-relevant args
// (`U: Universe`, `T: Type<U>`) are COORDINATES — they are carried by
// `AsTrait`/`Interface` as ATBs and `AsType`/`Domain` as params, exactly
// like `List<U, T>` — and the term args (`L1`, `L2`) are carried by the `Domain`
// record. The level fold is emitted RAW (`InU<U, T> = Max<U,
// OfType<List::AsType<U, T>>>`) and rustc reduces it; the Girard-dangerous
// ∀T object no longer exists in the object language (no Succ node — zero
// LSucc bounds anywhere; the p14 cap bound is DEAD). The `U = L2`
// instantiation is FORMABLE now (tooth 5 below).
// ══════════════════════════════════════════════════════════════════════════

dtt_macros::dtt! {
    decl zfn ListBinOp<
        U: Universe,
        T: Type<U>,
        L1: List::AsTrait<U = U, T = T>,
        L2: List::AsTrait<U = U, T = T>
    >: List::AsTrait<U = U, T = T>;
}

// ══════════════════════════════════════════════════════════════════════════
// T6 — the zfn use case: Concat via the macro (the subscription).
//
// The telescope is RESTATED inline (the local-macro ruling); the decl is
// referenced by name → path only (`ListBinOp` — the convention places the
// emitted decl module at the user crate's root). The match lowers to the
// witness-in-record emission: the body-minted `M`, the `InputRec` record,
// ctor-keyed `Arm__{Nil,Cons}` handlers (the kernel hook + List's elim
// hook + the decl family with the arm RHS), ctor-keyed TMD impls (the
// Cons one carrying the p16 CASCADE BOUND — the forced deviation of
// err-pos-pass1-specform.txt), the `Capture`/`CapMotive` E0046
// exhaustiveness witness (with the `IH_Tail` GAT param — law 5), and the
// `Body`/`Fn`/`Apply` subscription — the double-projection `Compute`,
// total by construction (§8a's wall is dead).
// ══════════════════════════════════════════════════════════════════════════

dtt_macros::dtt! {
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

// ── the teeth (probe-16's ListBinOp battery, teeth 5–6 + the passability
//    control of p14's neg3; and probe-16's Concat battery, teeth 1–4) ──

// The teeth fns are compile-time assertions (never called — dead_code).
#[allow(dead_code)]
const _: () = {
    // ── tooth 6 (p16) — the RAW fold normalizes at a concrete point:
    //    InU<L0, TInt> = Max<L0, OfType<List::AsType<L0, TInt>>> ↝
    //    Max<L0, L0> ↝ L0 — i.e. AsType<L0, TInt>: Type<InU<..>> holds:
    //    `AsType<L0, TInt>: Type<InU<L0, TInt>>`, verbatim:
    fn g_fold<X: dtt::Type<ListBinOp::formation::InU<dtt::L0, TInt>>>() {}
    fn t_fold_alias() {
        g_fold::<ListBinOp::AsType<dtt::L0, TInt>>();
    }

    // ── tooth 5 (p16) — CAP RELOCATION: the Pi at U = L2 is FORMABLE.
    //    Under the coord scheme the ∀T object is gone (no Succ node to
    //    cap), so the instantiation at L2 just works. DEVIATION from the
    //    sketch (p16 pos.rs:523-534): the suggested cross-level nesting
    //    `List::AsType<L2, List::AsType<L1, ..>>` is impossible under
    //    STRICT levels, so an L2-level base type is minted locally (as TInt
    //    is at L0) and the nesting stays at L2.
    //    InU<L2, T_L2> = Max<L2, OfType<T_L2>> ↝ Max<L2, L2> ↝ L2.
    fn g_l2<X: dtt::Type<dtt::L2>>() {}
    fn t_cap_relocated() {
        g_l2::<ListBinOp::AsType<dtt::L2, T_L2>>();
    }

    // ── the InferUniv side of the same fold: the alias is the ATB value.
    fn t_univ_fold()
    where
        <ListBinOp::AsType<dtt::L0, TInt> as dtt::InferUniv>::Univ:
            dtt::Assert<ListBinOp::formation::InU<dtt::L0, TInt>>,
    {
    }

    // ── the monomorphism POSITIVE control (p14 neg3's `h` at the RIGHT
    //    level): one Interface impl = one level instantiation —
    //    Lambda<Body>: TypeCheck<AsType<L0, TInt>> holds concretely.
    fn t_mono_positive<X: dtt::TypeCheck<ListBinOp::AsType<dtt::L0, TInt>>>() {}
    fn t_mono_positive_call() {
        t_mono_positive::<ListBinOp::Lambda<Concat::Body<dtt::L0, TInt>>>();
    }

    // ── tooth 3 (p16) — passable: the defined zfn IS an inhabitant of the
    //    declared Pi — the subscription's `Fn` alias (the Concat module's).
    fn f_pass<X: ListBinOp::AsTrait<U = dtt::L0, T = TInt>>() {}
    fn t3_passable() {
        f_pass::<Concat::Fn<dtt::L0, TInt>>();
    }

    // ── tooth 4 (p16) — abstract-F application, zero bounds beyond the
    //    bounds: the record threads through the GAT param's ATB.
    fn t4_abstract_f<
        F: ListBinOp::AsTrait,
        Input: ListBinOp::TypeMotiveDomain<
            <F as ListBinOp::AsTrait>::U,
            <F as ListBinOp::AsTrait>::T,
            <F as ListBinOp::AsTrait>::M,
        >,
    >(
    ) {
    }
    fn t4_call() {
        t4_abstract_f::<Concat::Fn<dtt::L0, TInt>, Concat::InputRec<TCons, TCons>>();
    }

    // ── tooth 1 (p16, ported) — Concat(nil, L) = L (the Nil arm through
    //    the Pi surface).
    fn t1_nil_arm() where Concat::Apply<dtt::L0, TInt, TNil, TCons>: dtt::Assert<TCons> {}

    // ── tooth 2 (p16, ported) — Concat([3], [3]) = [3, 3]: β THROUGH THE
    //    RECURSION CLAUSE (the Cons arm's clause discharges at the ctor
    //    points — the wrongtooth trybuild fixture flips this witness).
    fn t2_cons_recursion()
    where
        Concat::Apply<dtt::L0, TInt, TCons, TCons>: dtt::Assert<CAx>,
    {
    }
};

// ── the Concat fixtures (probe-16 pos.rs:483, verbatim) ──

/// The `[3, 3]` shape — `Cons<I3, [3]>` (the tooth-2 witness).
pub type CAx = List::Cons<dtt::L0, TInt, I3, TCons>;
