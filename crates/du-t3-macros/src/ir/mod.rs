//! Lowered intermediate representation between `parse` + `analyze` and `emit`.

mod carrier;
mod cascade;
mod common;
pub mod dump;
mod match_;
mod pi_motive;

pub use carrier::{BlockSpec, CarrierSpec, LetBinding};
pub use cascade::{
    CascadeBody, CascadeSpec, ChildMod, HoleSpec, RetIndex, RetKind, RetSpec, ValueRetInfo,
};
pub use common::{
    CtorIndexInfo, DomainIndexInfo, DomainIndexTable, ScopeNesting, Telescope, TypeParam,
};
pub use match_::{ArmBody, ArmSpec, MatchAsTypeNf, MatchCaptureSpec, MatchKind, ScrutAtbCheck};
pub use pi_motive::{PiArmSpec, PiMotiveSpec};
