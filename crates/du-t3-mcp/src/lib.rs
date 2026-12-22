//! The official `rmcp` Model Context Protocol server for `du-t3`.
//!
//! Backed by `du_t3_driver::service::WorkspaceService` when the `driver`
//! feature is enabled; compiles as an empty stable crate otherwise.

#![cfg_attr(feature = "driver", feature(rustc_private))]

#[cfg(feature = "driver")]
mod server;

#[cfg(feature = "driver")]
pub use server::{
    CargoVerifyParams, CheckEqParams, CheckParams, DttMcpServer, EvalParams, FillHolesParams,
    FillSpec, FillsInput, FindByTypeParams, InspectGoalParams, InspectHoleParams, ListDomainParams,
    ListHolesParams, ListProgramParams, ShowDefinitionParams, SuggestArmsParams, new_server,
    run_stdio_blocking, serve_stdio,
};
