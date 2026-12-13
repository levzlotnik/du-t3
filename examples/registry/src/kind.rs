//! Column kinds, nullability wrappers, and resolved column representations.
//!
//! [`ColKind`] classifies a column as `Int`, `Float`, `Text`, or `Flag`.
//! [`NullableType`] describes a runtime cell type together with its
//! nullability, and [`WrapType`] is the type-level function that turns any
//! `T: Display` into `Option<T>` (nullable) or `T` (non-nullable).
//! [`ColRepr`] is the resolved representation of one column: its kind, its
//! nullability, its Rust cell type, and the runtime formatter for a cell.
//!
//! `ColKind::Repr` is the single point where a kind and a nullability meet, so
//! every downstream buffer, row, and table works with one concrete `CellTy`
//! per column instead of branching on nullability again.

use du_t3::std::{TBool, TNat};

du_t3::setup!();

du_t3::program! {
    /// The four runtime column kinds.
    zenum ColKind {
        /// A signed 64-bit integer column.
        Int,
        /// A 32-bit floating-point column.
        Float,
        /// An owned UTF-8 text column.
        Text,
        /// A boolean flag column.
        Flag,
    }

    /// The runtime cell type of a column together with its nullability.
    zstruct NullableType {
        /// The Rust cell type stored by the column buffer.
        type Ty;
        /// Whether cells of this type may be absent.
        const IS_NULLABLE: bool;
        /// Formats one cell for display, rendering an absent cell as `NULL`.
        fn format_value(cell: &Self::Ty) -> String;
    }

    /// Wraps `T` as `Option<T>` when `Nullable` is `TBool::True`, else as `T`.
    zfn WrapType<T: ::core::fmt::Display, Nullable: TBool::AsTrait>: NullableType::AsTrait {
        match Nullable {
            TBool::True => NullableType::AsTrait {
                type Ty = Option<T>;
                const IS_NULLABLE: bool = true;
                fn format_value(cell: &Option<T>) -> String {
                    match cell {
                        Some(value) => value.to_string(),
                        None => String::from("NULL"),
                    }
                }
            },
            TBool::False => NullableType::AsTrait {
                type Ty = T;
                const IS_NULLABLE: bool = false;
                fn format_value(cell: &T) -> String {
                    cell.to_string()
                }
            },
        }
    }

    /// The resolved representation of one column.
    zstruct ColRepr {
        /// The column's runtime kind.
        type Kind: ColKind::AsTrait;
        /// Whether the column accepts absent cells.
        type Nullable: TBool::AsTrait;
        /// The Rust cell type stored by the column buffer.
        type CellTy;
        /// The kind's stable diagnostic tag.
        const KIND_TAG: &'static str;
        /// Whether the column accepts absent cells.
        const IS_NULLABLE: bool;
        /// Formats one cell for display.
        fn format_value(cell: &Self::CellTy) -> String;
    }

    impl ColKind {
        /// The fixed byte width of a column kind.
        zfn ByteWidth<Self>: TNat::AsTrait {
            match Self {
                ColKind::Int => TNat::lit!(8),
                ColKind::Float => TNat::lit!(4),
                ColKind::Text => TNat::lit!(16),
                ColKind::Flag => TNat::lit!(1),
            }
        }

        /// Whether two column kinds are the same kind.
        zfn EqKind<Self, Other: ColKind::AsTrait>: TBool::AsTrait {
            match Self {
                ColKind::Int => match Other {
                    ColKind::Int => TBool::True,
                    ColKind::Float => TBool::False,
                    ColKind::Text => TBool::False,
                    ColKind::Flag => TBool::False,
                },
                ColKind::Float => match Other {
                    ColKind::Int => TBool::False,
                    ColKind::Float => TBool::True,
                    ColKind::Text => TBool::False,
                    ColKind::Flag => TBool::False,
                },
                ColKind::Text => match Other {
                    ColKind::Int => TBool::False,
                    ColKind::Float => TBool::False,
                    ColKind::Text => TBool::True,
                    ColKind::Flag => TBool::False,
                },
                ColKind::Flag => match Other {
                    ColKind::Int => TBool::False,
                    ColKind::Float => TBool::False,
                    ColKind::Text => TBool::False,
                    ColKind::Flag => TBool::True,
                },
            }
        }

        /// The resolved representation of kind `Self` with nullability
        /// `Nullable`.
        zfn Repr<Self, Nullable: TBool::AsTrait>: ColRepr::AsTrait {
            match Self {
                ColKind::Int => {
                    let NullTy: NullableType::AsTrait = WrapType::Call<i64, Nullable>;
                    ColRepr::AsTrait {
                        type Kind = ColKind::Int;
                        type Nullable = Nullable;
                        type CellTy = NullableType::Ty<NullTy>;
                        const KIND_TAG: &'static str = "Int";
                        const IS_NULLABLE: bool = <NullTy as NullableType::AsTrait>::IS_NULLABLE;
                        fn format_value(cell: &Self::CellTy) -> String {
                            <NullTy as NullableType::AsTrait>::format_value(cell)
                        }
                    }
                }
                ColKind::Float => {
                    let NullTy: NullableType::AsTrait = WrapType::Call<f32, Nullable>;
                    ColRepr::AsTrait {
                        type Kind = ColKind::Float;
                        type Nullable = Nullable;
                        type CellTy = NullableType::Ty<NullTy>;
                        const KIND_TAG: &'static str = "Float";
                        const IS_NULLABLE: bool = <NullTy as NullableType::AsTrait>::IS_NULLABLE;
                        fn format_value(cell: &Self::CellTy) -> String {
                            <NullTy as NullableType::AsTrait>::format_value(cell)
                        }
                    }
                }
                ColKind::Text => {
                    let NullTy: NullableType::AsTrait = WrapType::Call<String, Nullable>;
                    ColRepr::AsTrait {
                        type Kind = ColKind::Text;
                        type Nullable = Nullable;
                        type CellTy = NullableType::Ty<NullTy>;
                        const KIND_TAG: &'static str = "Text";
                        const IS_NULLABLE: bool = <NullTy as NullableType::AsTrait>::IS_NULLABLE;
                        fn format_value(cell: &Self::CellTy) -> String {
                            <NullTy as NullableType::AsTrait>::format_value(cell)
                        }
                    }
                }
                ColKind::Flag => {
                    let NullTy: NullableType::AsTrait = WrapType::Call<bool, Nullable>;
                    ColRepr::AsTrait {
                        type Kind = ColKind::Flag;
                        type Nullable = Nullable;
                        type CellTy = NullableType::Ty<NullTy>;
                        const KIND_TAG: &'static str = "Flag";
                        const IS_NULLABLE: bool = <NullTy as NullableType::AsTrait>::IS_NULLABLE;
                        fn format_value(cell: &Self::CellTy) -> String {
                            <NullTy as NullableType::AsTrait>::format_value(cell)
                        }
                    }
                }
            }
        }
    }
}
