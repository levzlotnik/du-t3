//! Domain emitters: inductive `zenum`s and record `zstruct`s sharing the
//! uniform `formation` submodule.

mod formation;
mod pi;
mod zenum;
mod zstruct;

pub use pi::emit_decl_zfn;
pub use zenum::emit_zenum;
pub use zstruct::emit_zstruct;
