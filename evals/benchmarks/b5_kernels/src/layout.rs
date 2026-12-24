//! 2D grid layouts (`GridLayout`) and runtime dimension projection (`RuntimeDims`).

du_t3::setup!();

use crate::dim::{Dim, USize};

du_t3::program! {
    use zfn crate::dim::Dim::{Mul as _, ToUSize as _};

    /// Compile-time 2D row-major grid layout.
    zstruct GridLayout {
        type Rows: Dim::Value;
        type Cols: Dim::Value;
        type Len: Dim::Value;
    }

    /// Runtime triple `(rows, cols, len)` for a `GridLayout`.
    zstruct RuntimeDims {
        const ROWS: usize;
        const COLS: usize;
        const LEN: usize;
    }

    /// Construct a `GridLayout` of shape `R x C` with `Len = R * C`.
    zfn MakeLayout<R: Dim::Value, C: Dim::Value>: GridLayout::Value {
        let L: Dim::Value = Dim::Mul<R, C>;
        GridLayout::Value {
            type Rows = R;
            type Cols = C;
            type Len = L;
        }
    }

    /// Transpose a 2D `GridLayout` (`R x C` -> `C x R`, canonicalizing through `MakeLayout`).
    zfn TransposeLayout<L: GridLayout::Value>: GridLayout::Value {
        MakeLayout<GridLayout::Cols<L>, GridLayout::Rows<L>>
    }

    /// Project a compile-time `GridLayout` into runtime `usize` dimensions.
    zfn LayoutDims<L: GridLayout::Value>: RuntimeDims::Value {
        let RU: USize::Value = Dim::ToUSize<GridLayout::Rows<L>>;
        let CU: USize::Value = Dim::ToUSize<GridLayout::Cols<L>>;
        let LU: USize::Value = Dim::ToUSize<GridLayout::Len<L>>;
        RuntimeDims::Value {
            const ROWS: usize = <RU as USize::Value>::VALUE;
            const COLS: usize = <CU as USize::Value>::VALUE;
            const LEN: usize = <LU as USize::Value>::VALUE;
        }
    }
}
