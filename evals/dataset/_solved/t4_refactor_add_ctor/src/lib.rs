//! Refactor task: extend a three-constructor event pipeline with `Pause`.

pub mod event;
pub mod machine;
pub mod runtime;

pub use event::{Event, EventList};
pub use machine::{Next, Run, State, run_state};
pub use runtime::{RuntimeEvent, event_codes, replay};