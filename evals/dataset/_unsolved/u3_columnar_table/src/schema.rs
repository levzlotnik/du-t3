//! Type-level column specifications, bounded indices, and schema projection.

du_t3::setup!();
use du_t3::std::{TFin, TNat, TVec};

du_t3::program! {
    extern TVec::Index is zfn;

    /// Runtime column kinds.
    zenum ColKind {
        Int,
        Float,
        Text,
        Flag,
    }

    /// One column of a table schema.
    zstruct ColSpec {
        type Kind: ColKind::Value;
        const NAME: &'static str;
    }

    /// A bounded column index below `Bound`.
    zstruct ColIndex<Bound: TNat::Value> {
        type Ix: TFin::Value<N = Bound>;
    }

    /// Project schema `S` onto the bounded indices `Indices`.
    zfn Select<
        Len: TNat::Value,
        S: TVec::Value<ColSpec::AsType, N = Len>,
        Indices: TVec::Value<ColIndex::AsType<Len>>,
    >: TVec::Value<ColSpec::AsType, N = Indices::N> {
        match Indices as TVec::Value<ColIndex::AsType<Len>, N: TNat::Value = Indices::N> {
            TVec::VNil<ColIndex::AsType<Len>> => TVec::VNil<ColSpec::AsType>,
            TVec::VCons<
                ColIndex::AsType<Len>,
                Head: ColIndex::Value<Len>,
                Tail: TVec::Value<ColIndex::AsType<Len>>,
            > => TVec::VCons<
                ColSpec::AsType,
                TVec::Index<ColSpec::AsType, S, ColIndex::Ix<Len, Head>>,
                Select<Len, S, Tail>
            >,
        }
    }
}

/// A non-nullable integer column named `id`.
#[derive(Debug, Default)]
pub struct IdCol;

impl ColSpec::Interface for IdCol {
    type Kind = ColKind::Int;
    const NAME: &'static str = "id";
}

/// A nullable float column named `score`.
#[derive(Debug, Default)]
pub struct ScoreCol;

impl ColSpec::Interface for ScoreCol {
    type Kind = ColKind::Float;
    const NAME: &'static str = "score";
}

/// A non-nullable text column named `name`.
#[derive(Debug, Default)]
pub struct NameCol;

impl ColSpec::Interface for NameCol {
    type Kind = ColKind::Text;
    const NAME: &'static str = "name";
}

/// A non-nullable boolean column named `active`.
#[derive(Debug, Default)]
pub struct ActiveCol;

impl ColSpec::Interface for ActiveCol {
    type Kind = ColKind::Flag;
    const NAME: &'static str = "active";
}

/// The literal two.
pub type Two = TNat::lit!(2);
/// The literal three.
pub type Three = TNat::lit!(3);

/// Index 0 below 3.
pub struct Ix0Of3;

impl ColIndex::Interface<Three> for Ix0Of3 {
    type Ix = TFin::lit!(0 below 3);
}

/// Index 1 below 3.
pub struct Ix1Of3;

impl ColIndex::Interface<Three> for Ix1Of3 {
    type Ix = TFin::lit!(1 below 3);
}

/// Index 2 below 3.
pub struct Ix2Of3;

impl ColIndex::Interface<Three> for Ix2Of3 {
    type Ix = TFin::lit!(2 below 3);
}

/// A three-column schema: `id`, `score`, `name`.
pub type Schema3 = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
];

/// A four-column schema: `id`, `score`, `name`, `active`.
pub type Schema4 = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<ActiveCol>,
];