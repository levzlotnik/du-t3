//! Userspace generic runtime kernels over [`Grid`] and [`Signal`].
//!
//! Task: implement all 7 generic Rust kernels below with clean userspace
//! `Value`-color signatures and `where` clauses (move them into
//! `du_t3::program!` with `use ... is zfn` / `extern ... is zfn` so you can write `::Value`, `:=`,
//! `Eval<L> = R`, and `<ZfnApp as Dom::Value>::ITEM` with zero `::Expr`,
//! `HasEval`, `__NF`, `IsDefEq`, `Dtt::Evaluator`, or `__CanCall` leaks).

du_t3::setup!();
use du_t3::std::TNat;

use crate::dim::{Dim, SliceIdx};
use crate::layout::{GridLayout, MakeLayout};
use crate::view::{Grid, Signal, TransposedGrid, Window};

/// Read the element at compile-time-verified linear index `I` (`I::Cap := L::Len`).
///
/// Out-of-bounds indices fail to compile:
/// ```compile_fail
/// use du_t3_eval_b5_kernels::{get_linear, Dim, Grid, MakeLayout, SliceIdx};
/// type L22 = du_t3::Eval<MakeLayout<Dim::lit!(2), Dim::lit!(2)>>;
/// let g = Grid::<L22>::from_vec(vec![1.0, 2.0, 3.0, 4.0]);
/// type OutOfBounds = SliceIdx::ISucc<
///     Dim::lit!(4),
///     SliceIdx::ISucc<
///         Dim::lit!(3),
///         SliceIdx::ISucc<
///             Dim::lit!(2),
///             SliceIdx::ISucc<Dim::lit!(1), SliceIdx::IZero<Dim::lit!(1)>>,
///         >,
///     >,
/// >;
/// let _ = get_linear::<L22, OutOfBounds>(&g);
/// ```
pub fn get_linear<L: GridLayout::Value, I: SliceIdx::Value>(_grid: &Grid<L>) -> f32 {
    todo!("constrain I::Cap := GridLayout::Len<L> and project SliceIdx::ToUSize<I>")
}

/// Elementwise addition of two grids with definitionally equal `Rows` and `Cols`.
///
/// Mismatched shapes fail to compile:
/// ```compile_fail
/// use du_t3_eval_b5_kernels::{add_grids, Dim, Grid, MakeLayout};
/// type L23 = du_t3::Eval<MakeLayout<Dim::lit!(2), Dim::lit!(3)>>;
/// type L32 = du_t3::Eval<MakeLayout<Dim::lit!(3), Dim::lit!(2)>>;
/// let a = Grid::<L23>::from_vec(vec![1.0; 6]);
/// let b = Grid::<L32>::from_vec(vec![2.0; 6]);
/// let _ = add_grids(&a, &b);
/// ```
pub fn add_grids<LA: GridLayout::Value, LB: GridLayout::Value>(
    _a: &Grid<LA>,
    _b: &Grid<LB>,
) -> Grid<LA> {
    todo!("require Rows and Cols definitional equality via `:=` and sum elementwise")
}

/// Transpose a 2D grid (`R x C` -> `C x R`), returning the quoted [`TransposedGrid<L>`].
pub fn transpose<L: GridLayout::Value>(_grid: &Grid<L>) -> TransposedGrid<L> {
    todo!("bound TransposeLayout<L> / LayoutDims<L> and transpose row-major data")
}

/// Zero-copy reshape between any two layouts with definitionally equal element count `Len`.
///
/// Reshaping a `2 x 3` grid to `2 x 4` fails to compile:
/// ```compile_fail
/// use du_t3_eval_b5_kernels::{reshape, Dim, Grid, MakeLayout};
/// type L23 = du_t3::Eval<MakeLayout<Dim::lit!(2), Dim::lit!(3)>>;
/// type L24 = du_t3::Eval<MakeLayout<Dim::lit!(2), Dim::lit!(4)>>;
/// let a = Grid::<L23>::from_vec(vec![1.0; 6]);
/// let _: Grid<L24> = reshape(a);
/// ```
pub fn reshape<LA: GridLayout::Value, LB: GridLayout::Value>(_grid: Grid<LA>) -> Grid<LB> {
    todo!("require GridLayout::Len<LA> := GridLayout::Len<LB> and reuse backing buffer")
}

/// 2D matrix multiplication `(R x K) * (K x C) -> (R x C)`.
///
/// `R`, `K`, and `C` must be inferred directly from `LA` and `LB` (no turbofish at call sites).
/// Mismatched inner dimensions fail to compile:
/// ```compile_fail
/// use du_t3_eval_b5_kernels::{matmul_2d, Dim, Grid, MakeLayout};
/// type L23 = du_t3::Eval<MakeLayout<Dim::lit!(2), Dim::lit!(3)>>;
/// type L42 = du_t3::Eval<MakeLayout<Dim::lit!(4), Dim::lit!(2)>>;
/// let a = Grid::<L23>::from_vec(vec![1.0; 6]);
/// let b = Grid::<L42>::from_vec(vec![1.0; 8]);
/// let _ = matmul_2d(&a, &b);
/// ```
pub fn matmul_2d<
    R: Dim::Value,
    K: Dim::Value,
    C: Dim::Value,
    LA: GridLayout::Value,
    LB: GridLayout::Value,
>(
    _a: &Grid<LA>,
    _b: &Grid<LB>,
) -> Grid<Eval<MakeLayout<R, C>>> {
    todo!("use `Eval<...> = ...` directional equalities so R, K, C infer from LA and LB")
}

/// Concatenate two 1D signals of lengths `N` and `M` into a signal of length `N + M`.
pub fn concat_signals<N: Dim::Value, M: Dim::Value>(
    _a: &Signal<N>,
    _b: &Signal<M>,
) -> Signal<Eval<Dim::Add<N, M>>> {
    todo!("bound Dim::Add<N, M> and concatenate slices")
}

/// Borrow a compile-time-verified slice window `[Start .. Start + Len)` from `Signal<Cap>`.
///
/// A window extending past `Cap` fails to compile:
/// ```compile_fail
/// use du_t3::std::TNat;
/// use du_t3_eval_b5_kernels::{slice_window, Dim, Signal};
/// let s = Signal::<Dim::lit!(4)>::from_vec(vec![1.0, 2.0, 3.0, 4.0]);
/// let _ = slice_window::<TNat::lit!(2), Dim::lit!(3), _>(&s);
/// ```
pub fn slice_window<'a, Start: TNat::Value, Len: Dim::Value, Cap: Dim::Value>(
    _sig: &'a Signal<Cap>,
) -> Window<'a, Start, Len, Cap> {
    todo!("require Dim::Le<NatPlusDim<Start, Len>, Cap> := TBool::True and slice")
}
