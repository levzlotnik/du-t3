//! Lowered intermediate representation between `parse` + `analyze` and `emit`.

mod attach;
mod carrier;
mod cascade;
mod common;
mod match_;
mod pi;

pub use attach::AttachSpec;
pub use carrier::{BlockSpec, CarrierSpec, LetBinding};
pub use cascade::{CascadeBody, CascadeSpec, ChildMod, HoleSpec, Precond, RetSpec};
pub use common::{
    CtorIndexInfo, DomainIndexInfo, DomainIndexTable, ScopeNesting, Telescope, TypeParam,
};
pub use match_::{ArmBody, ArmSpec, MatchCaptureSpec, ScrutAtbCheck};
pub use pi::PiSigSpec;
