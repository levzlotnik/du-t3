//! Domain emitters: the three uniform domain kinds (`zenum`, `zstruct`,
//! `decl zfn`) and the formation position they share.

pub mod formation;
pub mod pi;
pub mod zenum;
pub mod zstruct;

pub use pi::emit_pi;
pub use zenum::emit_zenum;
pub use zstruct::emit_zstruct;
