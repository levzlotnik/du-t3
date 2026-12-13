//! Type-level and runtime integration tests for the columnar registry.
//!
//! The type-level half asserts that schema measures, index projections, and
//! schema selection compute the expected normal forms. The runtime half drives
//! a table end to end: typed rows, erased column dispatch, an empty schema, and
//! a user-defined column.

du_t3::setup!();
use du_t3::std::*;
use du_t3_example_registry::*;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

/// A concrete index witness for the `TFin` point `I` below `Len`.
pub struct FinIx<I>(core::marker::PhantomData<I>);

impl<Len: TNat::AsTrait, I: TFin::AsTrait<N = Len>> ColIndex::Interface<Len> for FinIx<I> {
    type Ix = I;
}

/// The `TFin` point `0 below 4`.
pub type Ix0 = TFin::lit!(0 below 4);
/// The `TFin` point `2 below 4`.
pub type Ix2 = TFin::lit!(2 below 4);
/// The `TFin` point `1 below 4`.
pub type Ix1 = TFin::lit!(1 below 4);

/// The column witness for index `2 below 4` of a four-column schema.
pub type ColIx2 = ColIndex::Data<TNat::lit!(4), FinIx<Ix2>>;
/// The column witness for index `0 below 4` of a four-column schema.
pub type ColIx0 = ColIndex::Data<TNat::lit!(4), FinIx<Ix0>>;
/// The column witness for index `1 below 4` of a four-column schema.
pub type ColIx1 = ColIndex::Data<TNat::lit!(4), FinIx<Ix1>>;

/// The schema with exactly the four index witnesses, in schema order.
pub type AllIndices = TVec::lit![
    ColIndex::AsType<TNat::lit!(4)>;
    ColIx0,
    ColIx1,
    ColIx2,
    ColIx0
];

#[test]
fn type_level_column_kinds() {
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Int>, TNat::lit!(8)>();
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Float>, TNat::lit!(4)>();
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Text>, TNat::lit!(16)>();
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Flag>, TNat::lit!(1)>();

    assert_defeq::<ColKind::EqKind::Call<ColKind::Int, ColKind::Int>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Float, ColKind::Float>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Text, ColKind::Text>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Flag, ColKind::Flag>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Int, ColKind::Float>, TBool::False>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Text, ColKind::Flag>, TBool::False>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Flag, ColKind::Int>, TBool::False>();
}

#[test]
fn type_level_schema_measures() {
    assert_defeq::<RowWidth::Call<FourColumnSchema>, TNat::lit!(29)>();
    assert_defeq::<RowWidth::Call<ThreeColumnSchema>, TNat::lit!(28)>();
    assert_defeq::<RowWidth::Call<IdOnlySchema>, TNat::lit!(8)>();
    assert_defeq::<RowWidth::Call<TVec::VNil<ColSpec::AsType>>, TNat::Zero>();

    assert_defeq::<NullableCount::Call<FourColumnSchema>, TNat::lit!(1)>();
    assert_defeq::<NullableCount::Call<ThreeColumnSchema>, TNat::lit!(1)>();
    assert_defeq::<NullableCount::Call<IdOnlySchema>, TNat::Zero>();
    assert_defeq::<NullableCount::Call<TVec::VNil<ColSpec::AsType>>, TNat::Zero>();

    assert_defeq::<SchemaLen<FourColumnSchema>, TNat::lit!(4)>();
    assert_defeq::<SchemaLen<IdOnlySchema>, TNat::lit!(1)>();
}

#[test]
fn type_level_column_projection() {
    type IdAt0 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(0 below 4)>;
    type ScoreAt1 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(1 below 4)>;
    type NameAt2 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(2 below 4)>;
    type ActiveAt3 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(3 below 4)>;

    assert_defeq::<IdAt0, ColSpec::Data<IdCol>>();
    assert_defeq::<ScoreAt1, ColSpec::Data<ScoreCol>>();
    assert_defeq::<NameAt2, ColSpec::Data<NameCol>>();
    assert_defeq::<ActiveAt3, ColSpec::Data<ActiveCol>>();
}

#[test]
fn type_level_schema_selection() {
    type Projected = Select::Call<TNat::lit!(4), FourColumnSchema, AllIndices>;
    type Expected = TVec::lit![
        ColSpec::AsType;
        ColSpec::Data<IdCol>,
        ColSpec::Data<ScoreCol>,
        ColSpec::Data<NameCol>,
        ColSpec::Data<IdCol>
    ];
    assert_defeq::<Projected, Expected>();

    type Swapped = Select::Call<
        TNat::lit!(4),
        FourColumnSchema,
        TVec::lit![ColIndex::AsType<TNat::lit!(4)>; ColIx2, ColIx0],
    >;
    assert_defeq::<
        Swapped,
        TVec::lit![ColSpec::AsType; ColSpec::Data<NameCol>, ColSpec::Data<IdCol>],
    >();
}

#[test]
fn type_level_cell_types() {
    fn id_is_i64(cell: CellOf<ColSpec::Data<IdCol>>) -> i64 {
        cell
    }
    fn score_is_optional_f32(cell: CellOf<ColSpec::Data<ScoreCol>>) -> Option<f32> {
        cell
    }
    fn name_is_string(cell: CellOf<ColSpec::Data<NameCol>>) -> String {
        cell
    }
    fn active_is_bool(cell: CellOf<ColSpec::Data<ActiveCol>>) -> bool {
        cell
    }

    let _ = id_is_i64;
    let _ = score_is_optional_f32;
    let _ = name_is_string;
    let _ = active_is_bool;
}

#[test]
fn type_level_lens_projection() {
    type L0 = Focus::Call<FourColumnSchema, TFin::lit!(0 below 4)>;
    type L1 = Focus::Call<FourColumnSchema, TFin::lit!(1 below 4)>;
    type L2 = Focus::Call<FourColumnSchema, TFin::lit!(2 below 4)>;
    type L3 = Focus::Call<FourColumnSchema, TFin::lit!(3 below 4)>;

    assert_defeq::<ColLens::Spec<FourColumnSchema, L0>, ColSpec::Data<IdCol>>();
    assert_defeq::<ColLens::Spec<FourColumnSchema, L1>, ColSpec::Data<ScoreCol>>();
    assert_defeq::<ColLens::Spec<FourColumnSchema, L2>, ColSpec::Data<NameCol>>();
    assert_defeq::<ColLens::Spec<FourColumnSchema, L3>, ColSpec::Data<ActiveCol>>();

    assert_defeq::<ColLens::Columns<FourColumnSchema, L0>, SchemaCols<FourColumnSchema>>();
    assert_defeq::<ColLens::Columns<FourColumnSchema, L1>, SchemaCols<FourColumnSchema>>();
    assert_defeq::<ColLens::Columns<FourColumnSchema, L2>, SchemaCols<FourColumnSchema>>();
    assert_defeq::<ColLens::Columns<FourColumnSchema, L3>, SchemaCols<FourColumnSchema>>();
}

#[test]
fn runtime_table_round_trip() {
    let mut table = TableRegistry::<FourColumnSchema>::new();
    assert_eq!(table.col_count(), 4);
    assert_eq!(table.row_byte_width(), 29);
    assert_eq!(table.nullable_count(), 1);
    assert_eq!(table.row_count(), 0);
    assert_eq!(
        table.describe_schema(),
        vec![
            String::from("id:Int (nullable=false, rows=0)"),
            String::from("score:Float (nullable=true, rows=0)"),
            String::from("name:Text (nullable=false, rows=0)"),
            String::from("active:Flag (nullable=false, rows=0)"),
        ]
    );

    table.insert_row(row![1_i64, None, String::from("ada"), true]);
    table.insert_row(row![2_i64, Some(9.5_f32), String::from("grace"), false]);

    assert_eq!(table.row_count(), 2);
    assert_eq!(
        table.cells(),
        vec![
            vec![String::from("1"), String::from("2")],
            vec![String::from("NULL"), String::from("9.5")],
            vec![String::from("ada"), String::from("grace")],
            vec![String::from("true"), String::from("false")],
        ]
    );
    assert_eq!(
        table.describe_schema(),
        vec![
            String::from("id:Int (nullable=false, rows=2)"),
            String::from("score:Float (nullable=true, rows=2)"),
            String::from("name:Text (nullable=false, rows=2)"),
            String::from("active:Flag (nullable=false, rows=2)"),
        ]
    );
}

#[test]
fn runtime_column_views() {
    let mut table = TableRegistry::<FourColumnSchema>::new();
    table.insert_row(row![3_i64, None, String::from("lin"), true]);

    let id = table.column_view::<TFin::lit!(0 below 4)>();
    assert_eq!(id.col_name(), "id");
    assert_eq!(id.kind_tag(), "Int");
    assert!(!id.is_nullable());
    assert_eq!(id.format_cell(0), Some(String::from("3")));

    let score = table.column_view::<TFin::lit!(1 below 4)>();
    assert!(score.is_nullable());
    assert_eq!(score.format_cell(0), Some(String::from("NULL")));
    assert_eq!(score.format_cell(9), None);

    assert_eq!(table.column_name::<TFin::lit!(0 below 4)>(), "id");
    assert_eq!(table.column_name::<TFin::lit!(1 below 4)>(), "score");
    assert_eq!(table.column_name::<TFin::lit!(2 below 4)>(), "name");
    assert_eq!(table.column_name::<TFin::lit!(3 below 4)>(), "active");
}

#[test]
fn runtime_typed_columns() {
    let mut table = TableRegistry::<FourColumnSchema>::new();
    table.insert_row(row![4_i64, Some(1.5_f32), String::from("ada"), true]);
    table.insert_row(row![5_i64, None, String::from("lin"), false]);

    let ids: &[i64] = table.column::<TFin::lit!(0 below 4)>();
    assert_eq!(ids, &[4, 5]);

    let scores: &[Option<f32>] = table.column::<TFin::lit!(1 below 4)>();
    assert_eq!(scores, &[Some(1.5_f32), None]);

    let names: &[String] = table.column::<TFin::lit!(2 below 4)>();
    assert_eq!(names, &[String::from("ada"), String::from("lin")]);

    let active: &[bool] = table.column::<TFin::lit!(3 below 4)>();
    assert_eq!(active, &[true, false]);
}

#[test]
fn runtime_visit_columns() {
    let table = TableRegistry::<FourColumnSchema>::new();
    let mut names = Vec::new();
    let mut tags = Vec::new();
    let mut nullable = Vec::new();
    table.visit_columns(|column| {
        names.push(column.col_name());
        tags.push(column.kind_tag());
        nullable.push(column.is_nullable());
    });

    assert_eq!(names, vec!["id", "score", "name", "active"]);
    assert_eq!(tags, vec!["Int", "Float", "Text", "Flag"]);
    assert_eq!(nullable, vec![false, true, false, false]);
}

#[test]
fn runtime_empty_schema() {
    let mut table = TableRegistry::<TVec::VNil<ColSpec::AsType>>::new();
    assert_eq!(table.col_count(), 0);
    assert_eq!(table.row_count(), 0);
    assert_eq!(table.row_byte_width(), 0);
    assert_eq!(table.nullable_count(), 0);
    assert!(table.describe_schema().is_empty());
    assert!(table.cells().is_empty());

    table.insert_row(row![]);
    assert_eq!(table.row_count(), 0);
}

#[test]
fn runtime_custom_column() {
    struct Score64Col;

    impl ColSpec::Interface for Score64Col {
        type Repr = ColKind::Repr::Call<ColKind::Int, TBool::True>;
        const NAME: &'static str = "score64";
    }

    type CustomSchema = TVec::lit![ColSpec::AsType; ColSpec::Data<Score64Col>];

    assert_defeq::<RowWidth::Call<CustomSchema>, TNat::lit!(8)>();
    assert_defeq::<NullableCount::Call<CustomSchema>, TNat::lit!(1)>();

    let mut table = TableRegistry::<CustomSchema>::new();
    table.insert_row(row![Some(11_i64)]);
    table.insert_row(row![None]);

    assert_eq!(table.col_count(), 1);
    assert_eq!(table.row_count(), 2);
    assert_eq!(
        table.describe_schema(),
        vec![String::from("score64:Int (nullable=true, rows=2)")]
    );
    assert_eq!(
        table.cells(),
        vec![vec![String::from("11"), String::from("NULL")]]
    );
    assert_eq!(table.column_name::<TFin::lit!(0 below 1)>(), "score64");
    assert_eq!(
        table.column::<TFin::lit!(0 below 1)>(),
        &[Some(11_i64), None]
    );
}
