//! Ordinary Rust runtime dispatch mirroring the type-level state machine.

/// Runtime event mirror used by the dispatcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuntimeEvent {
    /// Start the pipeline.
    Start,
    /// Carry a data payload.
    Data,
    /// Stop the pipeline.
    Stop,
    /// Pause or resume the pipeline.
    Pause,
}

/// Numeric wire code for a runtime event.
pub fn event_code(event: RuntimeEvent) -> usize {
    match event {
        RuntimeEvent::Start => 1,
        RuntimeEvent::Data => 2,
        RuntimeEvent::Stop => 3,
        RuntimeEvent::Pause => 4,
    }
}

/// Map runtime events to their wire codes.
pub fn event_codes(events: &[RuntimeEvent]) -> Vec<usize> {
    events.iter().map(|&event| event_code(event)).collect()
}

/// Replay runtime events, returning the final state code.
pub fn replay(events: &[RuntimeEvent]) -> usize {
    let mut state = 0usize;
    for &event in events {
        state = match (state, event) {
            (3, _) => 3,
            (0, RuntimeEvent::Start) => 1,
            (0, RuntimeEvent::Data) => 0,
            (0, RuntimeEvent::Stop) => 3,
            (0, RuntimeEvent::Pause) => 2,
            (1, RuntimeEvent::Start) => 1,
            (1, RuntimeEvent::Data) => 1,
            (1, RuntimeEvent::Stop) => 3,
            (1, RuntimeEvent::Pause) => 2,
            (2, RuntimeEvent::Start) => 1,
            (2, RuntimeEvent::Data) => 2,
            (2, RuntimeEvent::Stop) => 3,
            (2, RuntimeEvent::Pause) => 1,
            _ => state,
        };
    }
    state
}