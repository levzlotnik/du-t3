//! Event domain and its type-level interpretation.

du_t3::setup!();
use du_t3::std::{TBool, TNat};

du_t3::program! {
    /// Events accepted by the pipeline.
    zenum Event {
        Start,
        Data,
        Stop,
        Pause,
    }

    impl zenum Event {
        /// Numeric wire code for each event.
        zfn Code<Self>: TNat::Value {
            use Event::intro::*;
            match Self {
                Start => TNat::lit!(1),
                Data => TNat::lit!(2),
                Stop => TNat::lit!(3),
                Pause => TNat::lit!(4),
            }
        }

        /// Whether this event terminates the pipeline.
        zfn IsTerminal<Self>: TBool::Value {
            use Event::intro::*;
            match Self {
                Start => TBool::False,
                Data => TBool::False,
                Stop => TBool::True,
                Pause => TBool::False,
            }
        }
    }

    /// A cons-list of events.
    zenum EventList {
        ENil,
        ECons<Head: Event::Value, Tail: EventList::Value>,
    }

    impl zenum EventList {
        /// Event-list literal: `EventList::lit![Event::Start, Event::Stop]`.
        pub macro_rules! lit {
            () => { $crate::event::EventList::ENil };
            ($head:ty $(, $tail:ty)* $(,)?) => {
                $crate::event::EventList::ECons<
                    $head,
                    $crate::event::EventList::lit![$($tail),*]
                >
            };
        }
    }
}