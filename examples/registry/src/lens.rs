//! Static, zero-cost column lenses.
//!
//! A [`ColLens`] projects one column out of a table's [`Columns`] structure by
//! its bounded [`TFin`] index: `ColLens::Spec` names the column spec,
//! `ColLens::Columns` names the runtime column set, and `ColLens::get` borrows
//! that exact column buffer in compile-time struct field accesses with no
//! runtime index loop or `Option` fallback.
//!
//! [`Focus`] computes the lens inductively by matching the bounded index `Ix`
//! first (`FZero<K>` delegates to [`FocusHead`], `FSucc<Prev>` delegates to
//! [`FocusStep`]), discharging `VNil => !` as impossible in both helpers.

use crate::column::{ColumnBuf, ColumnView};
use crate::schema::ColSpec;
use crate::storage::{BuildSchemaOps, Columns, SchemaOps};
use du_t3::std::{TFin, TNat, TVec};

du_t3::setup!();

du_t3::program! {
    /// A static lens projecting one column out of the schema `S`'s columns.
    zstruct ColLens<S: TVec::AsTrait<ColSpec::AsType>> {
        /// The selected column spec.
        type Spec: ColSpec::AsTrait + 'static;
        /// The runtime column set of the schema.
        type Columns: crate::storage::Columns::AsTrait<S = S>;
        /// Borrows the typed column buffer selected by this lens.
        fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>;
    }
}

/// The structural lens witness for the head column of a `VCons` schema.
pub struct HeadLens<Head, Tail, TailOps>(
    core::marker::PhantomData<(Head, Tail, TailOps)>,
);

impl<Head, Tail, TailOps> ColLens::Interface<TVec::VCons<ColSpec::AsType, Head, Tail>>
    for HeadLens<Head, Tail, TailOps>
where
    Head: ColSpec::AsTrait + 'static,
    Tail: TVec::AsTrait<ColSpec::AsType>,
    TailOps: SchemaOps::AsTrait<Tail>,
{
    type Spec = Head;
    type Columns = Columns::Cons<Head, Tail, <TailOps as SchemaOps::AsTrait<Tail>>::Cols>;

    fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Head>> {
        &cols.col
    }
}

/// The structural lens witness stepping past the head column into `Inner`.
pub struct TailLens<Head, Tail, Inner>(
    core::marker::PhantomData<(Head, Tail, Inner)>,
);

impl<Head, Tail, Inner> ColLens::Interface<TVec::VCons<ColSpec::AsType, Head, Tail>>
    for TailLens<Head, Tail, Inner>
where
    Head: ColSpec::AsTrait,
    Tail: TVec::AsTrait<ColSpec::AsType>,
    Inner: ColLens::AsTrait<Tail>,
{
    type Spec = <Inner as ColLens::AsTrait<Tail>>::Spec;
    type Columns = Columns::Cons<Head, Tail, <Inner as ColLens::AsTrait<Tail>>::Columns>;

    fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>> {
        <Inner as ColLens::AsTrait<Tail>>::get(&cols.rest)
    }
}

du_t3::program! {
    /// Focuses on column 0 of a non-empty schema of length `Succ<K>`.
    zfn FocusHead<
        K: TNat::AsTrait,
        S: TVec::AsTrait<ColSpec::AsType, N = TNat::Succ<K>>,
    >: ColLens::AsTrait<S> {
        use du_t3::std::TVec::intro::*;
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<ColSpec::AsType> => !,
            VCons<
                ColSpec::AsType,
                Head: ColSpec::AsTrait + 'static,
                Tail: TVec::AsTrait<ColSpec::AsType>,
            > => ColLens::Data<
                TVec::VCons<ColSpec::AsType, Head, Tail>,
                HeadLens<Head, Tail, BuildSchemaOps::Call<Tail>>,
            >,
        }
    }

    /// Steps past the head column of a non-empty schema `S` of length
    /// `Succ<K>`, recursing with `Prev: TFin<N = K>` into the tail.
    zfn FocusStep<
        K: TNat::AsTrait,
        Prev: TFin::AsTrait<N = K>,
        S: TVec::AsTrait<ColSpec::AsType, N = TNat::Succ<K>>,
    >: ColLens::AsTrait<S> {
        use du_t3::std::TVec::intro::*;
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = TNat::Succ<K>> {
            VNil<ColSpec::AsType> => !,
            VCons<
                ColSpec::AsType,
                Head: ColSpec::AsTrait,
                Tail: TVec::AsTrait<ColSpec::AsType, N = K>,
            > => ColLens::Data<
                TVec::VCons<ColSpec::AsType, Head, Tail>,
                TailLens<Head, Tail, Focus::Call<Tail, Prev>>,
            >,
        }
    }

    /// Computes the static [`ColLens`] for bounded column index `Ix` of schema
    /// `S`.
    zfn Focus<
        S: TVec::AsTrait<ColSpec::AsType, N = Ix::N>,
        Ix: TFin::AsTrait,
    >: ColLens::AsTrait<S> {
        use du_t3::std::TFin::intro::*;
        match Ix as TFin::AsTrait<N: TNat::AsTrait = Ix::N> {
            FZero<K: TNat::AsTrait> => FocusHead::Call<K, S>,
            FSucc<Prev: TFin::AsTrait> => FocusStep::Call<Prev::N, Prev, S>,
        }
    }
}
