//! The official `lsp-server` + `lsp-types` language server for `du-t3`.
//!
//! Backed by `du_t3_driver::service::WorkspaceService` when the `driver`
//! feature is enabled; compiles as an empty stable crate otherwise.

#![cfg_attr(feature = "driver", feature(rustc_private))]

#[cfg(feature = "driver")]
mod server;

#[cfg(feature = "driver")]
pub use server::{path_to_uri, run_stdio, serve, uri_to_path};
