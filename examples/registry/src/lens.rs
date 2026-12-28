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
use crate::storage::{Columns, SchemaOps};
use du_t3::std::{TFin, TNat, TVec};

du_t3::setup!();

du_t3::program! {
    /// A static lens projecting one column out of the schema `S`'s columns.
    zstruct ColLens<S: TVec::Value<ColSpec::AsType>> {
        /// The selected column spec.
        type Spec: ColSpec::Value + 'static;
        /// The runtime column set of the schema.
        type Columns: crate::storage::Columns::Value<S = S>;
        /// Borrows the typed column buffer selected by this lens.
        fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>
        where
            Self::Spec: ColSpec::Value;
    }
}

/// The structural lens witness for the head column of a `VCons` schema.
pub struct HeadLens<Head, Tail, TailOps>(
    core::marker::PhantomData<(Head, Tail, TailOps)>,
);

impl<Head, Tail, TailOps> ColLens::Interface<TVec::VCons<ColSpec::AsType, Head, Tail>>
    for HeadLens<Head, Tail, TailOps>
where
    Head: ColSpec::Value + 'static,
    Tail: TVec::Value<ColSpec::AsType>,
    TailOps: SchemaOps::Expr<Tail>,
{
    type Spec = Head;
    type Columns =
        Columns::Cons<Head, Tail, ColumnBuf<Head>, <TailOps as SchemaOps::Expr<Tail>>::Cols>;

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
    Head: ColSpec::Value,
    Tail: TVec::Value<ColSpec::AsType>,
    Inner: ColLens::Expr<Tail>,
{
    type Spec = <Inner as ColLens::Expr<Tail>>::Spec;
    type Columns = Columns::Cons<
        Head,
        Tail,
        ColumnBuf<Head>,
        <Inner as ColLens::Expr<Tail>>::Columns,
    >;

    fn get(cols: &Self::Columns) -> &ColumnView::Data<ColumnBuf<Self::Spec>>
    where
        Self::Spec: ColSpec::Value,
    {
        <Inner as ColLens::Expr<Tail>>::get(&cols.rest)
    }
}

du_t3::program! {
    use crate::storage::BuildSchemaOps is zfn;

    /// Focuses on column 0 of a non-empty schema of length `Succ<K>`.
    zfn FocusHead<
        K: TNat::Value,
        S: TVec::Value<ColSpec::AsType, N = TNat::Succ<K>>,
    >: ColLens::Value<S> {
        use du_t3::std::TVec::intro::*;
        match S as TVec::Value<ColSpec::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<ColSpec::AsType> => !,
            VCons<
                ColSpec::AsType,
                Head: ColSpec::Value + 'static,
                Tail: TVec::Value<ColSpec::AsType>,
            > => ColLens::Data<
                TVec::VCons<ColSpec::AsType, Head, Tail>,
                HeadLens<Head, Tail, BuildSchemaOps<Tail>>,
            >,
        }
    }

    /// Steps past the head column of a non-empty schema `S` of length
    /// `Succ<K>`, recursing with `Prev: TFin<N = K>` into the tail.
    zfn FocusStep<
        K: TNat::Value,
        Prev: TFin::Value<N = K>,
        S: TVec::Value<ColSpec::AsType, N = TNat::Succ<K>>,
    >: ColLens::Value<S> {
        use du_t3::std::TVec::intro::*;
        match S as TVec::Value<ColSpec::AsType, N: TNat::Value = TNat::Succ<K>> {
            VNil<ColSpec::AsType> => !,
            VCons<
                ColSpec::AsType,
                Head: ColSpec::Value,
                Tail: TVec::Value<ColSpec::AsType, N = K>,
            > => ColLens::Data<
                TVec::VCons<ColSpec::AsType, Head, Tail>,
                TailLens<Head, Tail, Focus<Tail, Prev>>,
            >,
        }
    }

    /// Computes the static [`ColLens`] for bounded column index `Ix` of schema
    /// `S`.
    zfn Focus<
        S: TVec::Value<ColSpec::AsType, N = Ix::N>,
        Ix: TFin::Value,
    >: ColLens::Value<S> {
        use du_t3::std::TFin::intro::*;
        match Ix as TFin::Value<N: TNat::Value = Ix::N> {
            FZero<K: TNat::Value> => FocusHead<K, S>,
            FSucc<Prev: TFin::Value> => FocusStep<Prev::N, Prev, S>,
        }
    }
}
