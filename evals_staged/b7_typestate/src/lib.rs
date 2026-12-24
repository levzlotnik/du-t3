//! Tier-2 Eval B7: Greenfield capability-gated transactional typestate handle.
//!
//! # Task Specification
//!
//! Implement a `#![forbid(unsafe_code)]` compile-time-verified transactional
//! key-value store satisfying `tests/tx_pass.rs` and the three `compile_fail`
//! doctests below, using idiomatic `du_t3::program!` (`zenum`, `zstruct` with
//! `AsDynTrait`, `impl zenum`, and `$crate`-safe `pub macro_rules!`):
//!
//! 1. **`TxMode`** (`zenum`): `ReadOnly` and `ReadWrite`, with an attached
//!    `impl zenum TxMode` exposing:
//!    - `pub macro_rules! mode!` expanding `TxMode::mode!(ro)` -> `ReadOnly`
//!      and `TxMode::mode!(rw)` -> `ReadWrite` using `$crate::...` paths.
//!    - `zfn CanWrite<Self>: TBool::Value` (`ReadOnly => False`, `ReadWrite => True`).
//! 2. **`AuditEntry`** (`zstruct`): object-safe record with `fn kind(&self) -> &'static str;`,
//!    `fn detail(&self) -> String;`, and default method
//!    `fn summary(&self) -> String { format!("[{}] {}", self.kind(), self.detail()) }`.
//! 3. **`Store`**: in-memory `BTreeMap<String, String>` + `Vec<Box<dyn AuditEntry::AsDynTrait>>`
//!    supporting `Store::new()`, `get_committed(&self, key: &str) -> Option<&str>`,
//!    `audit_log(&self) -> &[Box<dyn AuditEntry::AsDynTrait>]`,
//!    `begin_ro(&mut self) -> Tx<'_, TxMode::ReadOnly, TNat::Zero>`, and
//!    `begin_rw(&mut self) -> Tx<'_, TxMode::ReadWrite, TNat::Zero>`.
//! 4. **`Tx<'a, M: TxMode::Value, Depth: TNat::Value>`**:
//!    - `get(&mut self, key: &str) -> Option<&str>` (any `M`, any `Depth`; logs `[READ] <key>`).
//!    - `set(&mut self, key: impl Into<String>, val: impl Into<String>)` (**only** when `M = TxMode::ReadWrite`; logs `[WRITE] <key>=<val>`).
//!    - `savepoint(self) -> Tx<'a, M, TNat::Succ<Depth>>` (pushes snapshot; logs `[SAVEPOINT] push`).
//!    - `rollback_savepoint(self) -> Tx<'a, M, Depth>` (**only** on `Succ<Depth>`; restores snapshot; logs `[SAVEPOINT] rollback`).
//!    - `release_savepoint(self) -> Tx<'a, M, Depth>` (**only** on `Succ<Depth>`; keeps staged writes; logs `[SAVEPOINT] release`).
//!    - `commit(self)` (**only** at `Depth = TNat::Zero`; commits staged map into `Store`).
//!
//! # Negative compile-time guarantees
//!
//! Writing inside a `ReadOnly` transaction does not compile:
//! ```compile_fail
//! use du_t3_eval_b7_typestate::Store;
//! let mut store = Store::new();
//! let mut tx = store.begin_ro();
//! tx.set("k", "v");
//! ```
//!
//! Rolling back a savepoint at depth 0 does not compile:
//! ```compile_fail
//! use du_t3_eval_b7_typestate::Store;
//! let mut store = Store::new();
//! let tx = store.begin_rw();
//! let _ = tx.rollback_savepoint();
//! ```
//!
//! Committing while a savepoint is still open does not compile:
//! ```compile_fail
//! use du_t3_eval_b7_typestate::Store;
//! let mut store = Store::new();
//! let tx = store.begin_rw().savepoint();
//! tx.commit();
//! ```

#![forbid(unsafe_code)]
