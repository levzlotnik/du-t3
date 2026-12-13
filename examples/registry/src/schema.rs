//! Table schemas: column specifications, schema-wide measures, and
//! type-level projections.
//!
//! A schema is a `TVec` of [`ColSpec`] points such as
//! `ColSpec::Data<IdCol>`, so the number of columns, their order, their byte
//! widths, and their nullability are all visible to the type system. The
//! declarative columns at the bottom of this module are four lines each: a
//! representation computed by `ColKind::Repr` and a schema name.
//!
//! [`RowWidth`] sums the fixed byte widths of a schema, [`NullableCount`]
//! counts its nullable columns, and [`Select`] projects a schema onto any
//! vector of bounded [`TFin`] indices.

use crate::kind::{ColKind, ColRepr};
use du_t3::std::{TBool, TFin, TNat, TVec};

du_t3::setup!();

du_t3::program! {
    /// One column of a table schema.
    zstruct ColSpec {
        /// The resolved representation of the column.
        type Repr: ColRepr::AsTrait;
        /// The column's schema name.
        const NAME: &'static str;
    }

    /// The sum of the fixed byte widths of every column in the schema `S`.
    zfn RowWidth<S: TVec::AsTrait<ColSpec::AsType>>: TNat::AsTrait {
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
            TVec::VNil<ColSpec::AsType> => TNat::Zero,
            TVec::VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
                TNat::Add::Call<
                    ColKind::ByteWidth::Call<ColRepr::Kind<ColSpec::Repr<Head>>>,
                    RowWidth::Call<Tail>,
                >,
        }
    }

    /// The number of nullable columns in the schema `S`.
    zfn NullableCount<S: TVec::AsTrait<ColSpec::AsType>>: TNat::AsTrait {
        match S as TVec::AsTrait<ColSpec::AsType, N: TNat::AsTrait = S::N> {
            TVec::VNil<ColSpec::AsType> => TNat::Zero,
            TVec::VCons<ColSpec::AsType, Head: ColSpec::AsTrait, Tail: TVec::AsTrait<ColSpec::AsType>> =>
                match ColRepr::Nullable<ColSpec::Repr<Head>> as TBool::AsTrait {
                    TBool::True => TNat::Succ<NullableCount::Call<Tail>>,
                    TBool::False => NullableCount::Call<Tail>,
                },
        }
    }

    /// A bounded column index: a `TFin` point strictly below `Bound`.
    ///
    /// `Select` consumes a vector of these witnesses rather than a bare
    /// `TVec` of `TFin` terms: an element of a `TVec` only carries the
    /// `TypeCheck` bound of its element family, and a `zstruct` witness is
    /// what re-exposes the index point itself (`ColIndex::Ix`) to the schema
    /// projection.
    zstruct ColIndex<Bound: TNat::AsTrait> {
        /// The index point itself, bounded by the parameter `Bound`.
        type Ix: TFin::AsTrait<N = Bound>;
    }

    /// The columns of the schema `S` selected by the bounded indices
    /// `Indices`.
    zfn Select<
        Len: TNat::AsTrait,
        S: TVec::AsTrait<ColSpec::AsType, N = Len>,
        Indices: TVec::AsTrait<ColIndex::AsType<Len>>,
    >: TVec::AsTrait<ColSpec::AsType, N = Indices::N> {
        match Indices as TVec::AsTrait<ColIndex::AsType<Len>, N: TNat::AsTrait = Indices::N> {
            TVec::VNil<ColIndex::AsType<Len>> => TVec::VNil<ColSpec::AsType>,
            TVec::VCons<
                ColIndex::AsType<Len>,
                Head: ColIndex::AsTrait<Len>,
                Tail: TVec::AsTrait<ColIndex::AsType<Len>>,
            > => TVec::VCons::<
                ColSpec::AsType,
                TVec::Index::Call<ColSpec::AsType, S, ColIndex::Ix<Len, Head>>,
                Select::Call<Len, S, Tail>,
            >,
        }
    }
}

/// The Rust cell type stored by the column `C`.
pub type CellOf<C> = <<C as ColSpec::AsTrait>::Repr as ColRepr::AsTrait>::CellTy;

/// The number of columns in the schema `S`.
pub type SchemaLen<S> = <S as TVec::HasElim<ColSpec::AsType>>::N;

/// A non-nullable `Int` column named `id`.
#[derive(Debug, Default)]
pub struct IdCol;

impl ColSpec::Interface for IdCol {
    type Repr = ColKind::Repr::Call<ColKind::Int, TBool::False>;
    const NAME: &'static str = "id";
}

/// A nullable `Float` column named `score`.
#[derive(Debug, Default)]
pub struct ScoreCol;

impl ColSpec::Interface for ScoreCol {
    type Repr = ColKind::Repr::Call<ColKind::Float, TBool::True>;
    const NAME: &'static str = "score";
}

/// A non-nullable `Text` column named `name`.
#[derive(Debug, Default)]
pub struct NameCol;

impl ColSpec::Interface for NameCol {
    type Repr = ColKind::Repr::Call<ColKind::Text, TBool::False>;
    const NAME: &'static str = "name";
}

/// A non-nullable `Flag` column named `active`.
#[derive(Debug, Default)]
pub struct ActiveCol;

impl ColSpec::Interface for ActiveCol {
    type Repr = ColKind::Repr::Call<ColKind::Flag, TBool::False>;
    const NAME: &'static str = "active";
}

/// A four-column schema: `id`, `score`, `name`, and `active`.
pub type FourColumnSchema = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<ActiveCol>
];

/// A three-column schema: `id`, `score`, and `name`.
pub type ThreeColumnSchema = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>
];

/// A single-column schema holding only `id`.
pub type IdOnlySchema = TVec::lit![ColSpec::AsType; ColSpec::Data<IdCol>];
