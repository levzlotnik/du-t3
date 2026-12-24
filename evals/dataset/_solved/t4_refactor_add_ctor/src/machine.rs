//! Type-level state machine and vector replay.

du_t3::setup!();
use du_t3::std::TNat;

use crate::event::{Event, EventList};

du_t3::program! {
    use zenum crate::event::Event as _;
    use zenum crate::event::EventList as _;

    /// Pipeline states.
    zenum State {
        Idle,
        Running,
        Paused,
        Done,
    }

    impl zenum State {
        /// Numeric code for each state.
        zfn Code<Self>: TNat::Value {
            use State::intro::*;
            match Self {
                Idle => TNat::lit!(0),
                Running => TNat::lit!(1),
                Paused => TNat::lit!(2),
                Done => TNat::lit!(3),
            }
        }
    }

    /// One state-machine transition.
    zfn Next<S: State::Value, E: Event::Value>: State::Value {
        use Event::intro::*;
        use State::intro::*;
        match S {
            Idle => match E {
                Start => Running,
                Data => Idle,
                Stop => Done,
                Pause => Paused,
            },
            Running => match E {
                Start => Running,
                Data => Running,
                Stop => Done,
                Pause => Paused,
            },
            Paused => match E {
                Start => Running,
                Data => Paused,
                Stop => Done,
                Pause => Running,
            },
            Done => Done,
        }
    }

    /// Replay an event list from state `S`.
    zfn Run<S: State::Value, Es: EventList::Value>: State::Value {
        use EventList::intro::*;
        match Es {
            ENil => S,
            ECons<Head: Event::Value, Tail: EventList::Value> => Run<Next<S, Head>, Tail>,
        }
    }

    /// Reify the final state code after replaying `Es` from `S`.
    pub fn run_state<S: State::Value, Es: EventList::Value>() -> usize
    where
        Run<S, Es>: State::Value,
        State::Code<Run<S, Es>>: TNat::Value,
        Eval<State::Code<Run<S, Es>>>: TNat::Reify,
    {
        TNat::to_usize::<State::Code<Run<S, Es>>>()
    }
}