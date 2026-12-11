//! Runtime and type-level integration tests for the schema-driven storage
//! registry showcase. Uses only the `du-t3` facade plus the example crate
//! itself, and carries no crate-level lint allowances.

du_t3::setup!();
use du_t3::std::*;
use du_t3_example_registry::*;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: Eval>() {}

type IdAt0 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(0 below 4)>;
type ScoreAt1 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(1 below 4)>;
type NameAt2 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(2 below 4)>;
type ActiveAt3 = TVec::Index::Call<ColSpec::AsType, FourColumnSchema, TFin::lit!(3 below 4)>;

#[test]
fn type_level_schema_algebra() {
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Int>, TNat::lit!(8)>();
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Float>, TNat::lit!(4)>();
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Text>, TNat::lit!(16)>();
    assert_defeq::<ColKind::ByteWidth::Call<ColKind::Flag>, TNat::lit!(1)>();

    assert_defeq::<ColKind::EqKind::Call<ColKind::Int, ColKind::Int>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Float, ColKind::Float>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Text, ColKind::Text>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Flag, ColKind::Flag>, TBool::True>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Int, ColKind::Float>, TBool::False>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Text, ColKind::Int>, TBool::False>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Flag, ColKind::Text>, TBool::False>();
    assert_defeq::<ColKind::EqKind::Call<ColKind::Float, ColKind::Flag>, TBool::False>();

    assert_defeq::<RowWidth::Call<FourColumnSchema>, TNat::lit!(29)>();
    assert_defeq::<RowWidth::Call<ThreeColumnSchema>, TNat::lit!(28)>();
    assert_defeq::<RowWidth::Call<IdOnlySchema>, TNat::lit!(8)>();

    assert_defeq::<NullableCount::Call<FourColumnSchema>, TNat::lit!(1)>();
    assert_defeq::<NullableCount::Call<ThreeColumnSchema>, TNat::lit!(1)>();
    assert_defeq::<NullableCount::Call<IdOnlySchema>, TNat::Zero>();
    assert_defeq::<NullableCount::Call<TVec::VNil<ColSpec::AsType>>, TNat::Zero>();

    assert_defeq::<IdAt0, ColSpec::Data<IdCol>>();
    assert_defeq::<ScoreAt1, ColSpec::Data<ScoreCol>>();
    assert_defeq::<NameAt2, ColSpec::Data<NameCol>>();
    assert_defeq::<ActiveAt3, ColSpec::Data<ActiveCol>>();
}

#[test]
fn runtime_registry_builds_and_formats_rows() {
    let mut table = TableRegistry::<FourColumnSchema>::new();
    assert_eq!(table.col_count(), 4);
    assert_eq!(table.row_byte_width(), 29);
    assert_eq!(table.nullable_count(), 1);
    assert_eq!(
        table.describe_schema(),
        vec![
            String::from("id:Int (nullable=false, rows=0)"),
            String::from("score:Float (nullable=true, rows=0)"),
            String::from("name:Text (nullable=false, rows=0)"),
            String::from("active:Flag (nullable=false, rows=0)"),
        ]
    );

    table
        .insert_row(vec![
            Cell::Int(1),
            Cell::Null,
            Cell::Text(String::from("alice")),
            Cell::Flag(true),
        ])
        .expect("a valid row with a nullable score is accepted");
    table
        .insert_row(vec![
            Cell::Int(2),
            Cell::Float(9.5),
            Cell::Text(String::from("bob")),
            Cell::Flag(false),
        ])
        .expect("a valid fully populated row is accepted");

    assert_eq!(
        table.column::<TFin::lit!(0 below 4)>().format_cell(0),
        Some(String::from("1"))
    );
    assert_eq!(
        table.column::<TFin::lit!(1 below 4)>().format_cell(0),
        Some(String::from("NULL"))
    );
    assert_eq!(
        table.column::<TFin::lit!(2 below 4)>().format_cell(0),
        Some(String::from("alice"))
    );
    assert_eq!(
        table.column::<TFin::lit!(3 below 4)>().format_cell(0),
        Some(String::from("true"))
    );
    assert_eq!(
        table.column::<TFin::lit!(1 below 4)>().format_cell(1),
        Some(String::from("9.5"))
    );
    assert_eq!(
        table.column::<TFin::lit!(3 below 4)>().format_cell(1),
        Some(String::from("false"))
    );
    assert_eq!(table.column::<TFin::lit!(0 below 4)>().format_cell(2), None);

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
fn runtime_registry_rejects_invalid_rows_without_partial_writes() {
    let mut table = TableRegistry::<FourColumnSchema>::new();
    table
        .insert_row(vec![
            Cell::Int(1),
            Cell::Null,
            Cell::Text(String::from("alice")),
            Cell::Flag(true),
        ])
        .expect("the baseline row is valid");
    let before = table.describe_schema();

    let wrong_length = table
        .insert_row(vec![Cell::Int(2)])
        .expect_err("a short row is rejected");
    assert!(wrong_length.contains("expects 4"));

    let null_id = table
        .insert_row(vec![
            Cell::Null,
            Cell::Null,
            Cell::Text(String::from("bob")),
            Cell::Flag(true),
        ])
        .expect_err("a null id is rejected");
    assert!(null_id.contains("`id`"));
    assert!(null_id.contains("nullable=false"));
    assert!(null_id.contains("Null"));

    let null_name = table
        .insert_row(vec![
            Cell::Int(3),
            Cell::Null,
            Cell::Null,
            Cell::Flag(false),
        ])
        .expect_err("a null name is rejected");
    assert!(null_name.contains("`name`"));
    assert!(null_name.contains("nullable=false"));

    let wrong_type = table
        .insert_row(vec![
            Cell::Text(String::from("not an int")),
            Cell::Null,
            Cell::Text(String::from("carol")),
            Cell::Flag(true),
        ])
        .expect_err("a text cell in an int column is rejected");
    assert!(wrong_type.contains("`id`"));
    assert!(wrong_type.contains("Int"));
    assert!(wrong_type.contains("rejects"));

    assert_eq!(table.describe_schema(), before);
}

#[test]
fn runtime_registry_dispatch_is_heterogeneous() {
    let table = TableRegistry::<FourColumnSchema>::new();
    let views: Vec<&dyn ColSpec::AsDynTrait> = vec![
        table.column::<TFin::lit!(0 below 4)>(),
        table.column::<TFin::lit!(1 below 4)>(),
        table.column::<TFin::lit!(2 below 4)>(),
        table.column::<TFin::lit!(3 below 4)>(),
    ];
    assert_eq!(
        views
            .iter()
            .map(|column| column.col_name())
            .collect::<Vec<&'static str>>(),
        vec!["id", "score", "name", "active"]
    );
    assert_eq!(
        views
            .iter()
            .map(|column| column.kind_tag())
            .collect::<Vec<&'static str>>(),
        vec!["Int", "Float", "Text", "Flag"]
    );
    assert_eq!(
        views
            .iter()
            .map(|column| column.is_nullable())
            .collect::<Vec<bool>>(),
        vec![false, true, false, false]
    );
}
