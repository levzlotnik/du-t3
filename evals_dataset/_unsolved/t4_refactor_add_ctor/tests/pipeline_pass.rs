//! Integration tests for the constructor-refactor task.

du_t3::setup!();
use du_t3::std::TNat;
use du_t3_ds_t4_refactor_add_ctor::*;

type Program = EventList::lit![
    Event::Start,
    Event::Data,
    Event::Pause,
    Event::Data,
    Event::Stop,
];
type FinalState = Run<State::Idle, Program>;

#[test]
fn pause_has_type_level_semantics() {
    assert_defeq::<Event::Code<Event::Pause>, TNat::lit!(4)>();
    assert_defeq::<Event::IsTerminal<Event::Pause>, du_t3::std::TBool::False>();
    assert_defeq::<State::Code<State::Paused>, TNat::lit!(2)>();
    assert_defeq::<FinalState, State::Done>();
    assert_eq!(run_state::<State::Idle, Program>(), 3);
}

#[test]
fn runtime_dispatch_matches_type_level() {
    let events = [
        RuntimeEvent::Start,
        RuntimeEvent::Data,
        RuntimeEvent::Pause,
        RuntimeEvent::Data,
        RuntimeEvent::Stop,
    ];
    assert_eq!(event_codes(&events), vec![1, 2, 4, 2, 3]);
    assert_eq!(replay(&events), 3);
    assert_eq!(replay(&events), run_state::<State::Idle, Program>());
}