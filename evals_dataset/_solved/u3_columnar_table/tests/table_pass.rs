//! Runtime and compile-time tests for the columnar table.

du_t3::setup!();
use du_t3::std::{TFin, TVec};
use du_t3_ds_u3_columnar_table::*;

type Idx0 = ColIndex::Data<Three, Ix0Of3>;
type Idx2 = ColIndex::Data<Three, Ix2Of3>;
type Projection = TVec::lit![ColIndex::AsType<Three>; Idx0, Idx2];
type ProjectedSchema = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<NameCol>,
];
type Combined = TVec::lit![
    ColSpec::AsType;
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<IdCol>,
    ColSpec::Data<ScoreCol>,
    ColSpec::Data<NameCol>,
    ColSpec::Data<ActiveCol>,
];

fn sample_table() -> Table<Schema3> {
    Table::from_columns(vec![
        Column::int("id", vec![1, 2, 3]),
        Column::float("score", vec![1.5, 2.5, 3.5]),
        Column::text("name", vec![String::from("a"), String::from("b"), String::from("c")]),
    ])
}

#[test]
fn schema_and_heterogeneous_formatting() {
    let table = sample_table();
    assert_eq!(table.row_count(), 3);
    assert_eq!(table.col_count(), 3);
    assert_eq!(
        table.describe_schema(),
        vec![
            String::from("id:int (rows=3)"),
            String::from("score:float (rows=3)"),
            String::from("name:text (rows=3)"),
        ]
    );
    assert_eq!(
        table.format_row(1),
        vec![String::from("2"), String::from("2.5"), String::from("b")]
    );
}

#[test]
fn typed_column_access_and_row_selection() {
    let table = sample_table();
    let score_column = table.column_typed::<TFin::lit!(1 below 3), ColKind::Float>();
    let scores: &[f64] = score_column.as_slice();
    assert_eq!(scores, &[1.5, 2.5, 3.5]);

    let selected = table.select(&[0, 2]);
    assert_eq!(selected.row_count(), 2);
    assert_eq!(
        selected.format_row(1),
        vec![String::from("3"), String::from("3.5"), String::from("c")]
    );

    let filtered = table.filter(|row| row.cell_text(0).as_deref() == Some("2"));
    assert_eq!(filtered.row_count(), 1);
    assert_eq!(filtered.format_row(0)[2], "b");
}

#[test]
fn projection_and_concatenation_preserve_schema() {
    let table = sample_table();
    let projected: Table<ProjectedSchema> = table.project::<Three, Projection, _>(&[0, 2]);
    assert_eq!(projected.col_count(), 2);
    assert_eq!(projected.format_row(0), vec![String::from("1"), String::from("a")]);
    assert_defeq::<Eval<Select<Three, Schema3, Projection>>, ProjectedSchema>();

    let active = Table::<Schema4>::from_columns(vec![
        Column::int("id", vec![4]),
        Column::float("score", vec![4.5]),
        Column::text("name", vec![String::from("d")]),
        Column::flag("active", vec![true]),
    ]);
    let combined: Table<Combined> = concat_schemas(&table, &active);
    assert_eq!(combined.col_count(), 7);
    assert_eq!(combined.row_count(), 3);
}