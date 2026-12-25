//! `du_t3::std::t_radix`: arbitrary-precision radix domains wired to all eight
//! `du-t3-builtins` radix literal proc-macros:
//!
//! - **Binary** (`TPosBin`, `TNNBin`, `TBin`): Coq-style canonical positive
//!   binary representation with full arbitrary-precision arithmetic (`Succ`,
//!   `Add`, `Sub`, `Mul`, `Negate`, `Cmp`) and `lit!` macros (`builtin_nn_bin_lit!`,
//!   `builtin_bin_lit!`).
//! - **Octal** (`TOctNz`, `TOctDigit`, `TPosOct`, `TNNOct`, `TOct`) wired to
//!   `builtin_nn_oct_lit!` / `builtin_oct_lit!`.
//! - **Decimal** (`TDecNz`, `TDecDigit`, `TPosDec`, `TNNDec`, `TDec`) wired to
//!   `builtin_nn_dec_lit!` / `builtin_dec_lit!`.
//! - **Hexadecimal** (`THexNz`, `THexDigit`, `TPosHex`, `TNNHex`, `THex`) wired
//!   to `builtin_nn_hex_lit!` / `builtin_hex_lit!`.

mod bin;
mod positional;

pub use bin::{TBin, TNNBin, TPosBin};
pub use positional::{
    TDec, TDecDigit, TDecNz, THex, THexDigit, THexNz, TNNDec, TNNHex, TNNOct, TOct, TOctDigit,
    TOctNz, TPosDec, TPosHex, TPosOct,
};
