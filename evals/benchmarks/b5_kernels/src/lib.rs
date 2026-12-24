//! Tier-2 Eval B5: Userspace generic `where` clauses and `NbE -> Mono` runtime interop.

pub mod dim;
pub mod kernels;
pub mod layout;
pub mod view;

pub use dim::{Dim, NatPlusDim, NatToUSize, SliceIdx, USize, dim_len};
pub use kernels::{
    add_grids, concat_signals, get_linear, matmul_2d, reshape, slice_window, transpose,
};
pub use layout::{GridLayout, LayoutDims, MakeLayout, RuntimeDims, TransposeLayout};
pub use view::{Grid, Signal, TransposedGrid, Window};
