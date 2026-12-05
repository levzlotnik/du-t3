//! Domain emitters: the three uniform domain kinds (`zenum`, `zstruct`,
//! `decl zfn`) and the formation position they share.

pub mod decl_zfn;
pub mod formation;
pub mod zenum;
pub mod zstruct;

pub use decl_zfn::emit_decl_zfn;
pub use zenum::emit_zenum;
pub use zstruct::emit_zstruct;
