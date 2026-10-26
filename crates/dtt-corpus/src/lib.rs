//! `dtt-corpus` — the corpus: the validated definitions as `dtt!` use
//! cases, the compile-time teeth, and (later) the trybuild negative suite.
//!
//! `#![allow(type_alias_bounds)]`: the emission's GAT projection aliases
//! carry their GAT-argument bounds verbatim from the golden (probe-10
//! pos.rs:679 `pub type MethodAsGAT<D, X: crate::XTrait> = ..`) — alias
//! bounds are decorative and rustc warns (`type_alias_bounds`, FINDINGS
//! §9.4); the golden's shape wins over the lint.

#![allow(type_alias_bounds)]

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
    // mod-root aliases:
    fn t_alias_entity()
    where
        Schema::Entity<Schema::Data<MySchema>>: dtt::Assert<E0>,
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
}
