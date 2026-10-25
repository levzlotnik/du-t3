//! `dtt-driver` — the future `rustc_driver` pass (T7+).
//!
//! A Clippy-shaped run over the crate, reading `TyCtxt` and querying the same
//! trait solver rustc uses: DTT-framed diagnostics at surface spans,
//! convention-consistency checks rustc cannot express, and convention-aware
//! fix suggestions. It is never a second kernel — it reads solver verdicts,
//! never alters acceptance. No code yet.
