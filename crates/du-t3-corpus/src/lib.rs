//! `du-t3-corpus` — validated end-to-end surface corpus for `du_t3::program!`.
//!
//! Split across independent submodules and `du_t3::program!` blocks to prove
//! lowering is purely syntactic and local (clause-functions never consult
//! domain ASTs; name resolution rides `use super::*;` chains and
//! `du_t3::prelude::*`). The `domains` submodule carries module-attached
//! `impl Dom { ... }` blocks (literal macros, associated `zfn`s with the
//! `Self` receiver, and pass-through Rust items), which sit in the same block
//! as the domain they extend.
//!
//! This crate depends on the `du-t3` facade alone and carries no crate-level
//! `#![allow(...)]`: `du_t3::setup!();` imports the kernel prelude, and every
//! emitted module brings its own lint allowances.

mod domains;
mod funcs;
mod lifetimes;
mod surface;

pub use domains::*;
pub use funcs::*;
pub use lifetimes::*;
pub use surface::*;
