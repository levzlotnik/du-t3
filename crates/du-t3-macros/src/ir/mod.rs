//! Pure intermediate representation between AST lowering (`lower/`) and token
//! emission (`emit/`). Contains only data structures — no parsing, no token
//! quoting, and no unused fields.

mod carrier;
mod cascade;
mod common;
mod match_;
mod pi;

pub use carrier::{BlockSpec, CarrierSpec, LetBinding};
pub use cascade::{CascadeBody, CascadeSpec, ChildMod, Precond, RetSpec};
pub use common::{
    CtorIndexInfo, DomainIndexInfo, DomainIndexTable, ScopeNesting, Telescope, TypeParam,
};
pub use match_::{ArmBody, ArmSpec, MatchCaptureSpec, ScrutAtbCheck};
pub use pi::{PiImplSpec, PiSigSpec};
