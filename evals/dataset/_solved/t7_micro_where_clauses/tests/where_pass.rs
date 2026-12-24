//! Integration tests for the `where`-clause micro-task.

du_t3::setup!();
use du_t3::std::{TFin, TNat, TVec};
use du_t3_ds_t7_micro_where_clauses::*;

type V2 = TVec::lit![TNat::AsType; TNat::lit!(4), TNat::lit!(5)];
type V2b = TVec::lit![TNat::AsType; TNat::lit!(8), TNat::lit!(9)];
type V3 = TVec::lit![TNat::AsType; TNat::lit!(1), TNat::lit!(2), TNat::lit!(3)];
type V5 = TVec::lit![
    TNat::AsType;
    TNat::lit!(4),
    TNat::lit!(5),
    TNat::lit!(1),
    TNat::lit!(2),
    TNat::lit!(3)
];

#[test]
fn lengths_and_indices() {
    assert_eq!(vec_len::<TNat::AsType, V2>(), 2);
    assert_eq!(same_length::<TNat::AsType, V2, V2b>(), 2);
    assert_eq!(fin_position::<TNat::lit!(3), TFin::lit!(2 below 3)>(), 2);
}

#[test]
fn directional_append_length() {
    assert_eq!(append_len::<TNat::AsType, V2, V3, V5>(), 5);
    assert_defeq::<TVec::Append<TNat::AsType, V2, V3>, V5>();
}