//! Credit- and phase-indexed protocol handles, where `du_t3::program!` turns
//! the wire-level state machine into a type index that rustc's trait solver
//! checks before any runtime code runs.
//!
//! The crate pairs a *type-level* protocol state with a live, borrowed
//! connection:
//!
//! * [`Phase`] names the four lifecycle phases (`Handshake`, `Open`,
//!   `Draining`, `Closed`).
//! * [`State`] is an ATB-indexed `zenum` whose two indices are the phase `P`
//!   and the remaining `Credits`. `Init`, `Ready<C>`, `Closing<C>`, and `Done`
//!   fix the phase and expose the credit count as an index.
//! * The attached `State::CanSend`, `State::IsClosed`, and `State::Grant`
//!   operations compute over those indices at the type level.
//! * [`Transport`] is a lifetime-parameterized stateful `zstruct` holding a
//!   borrowed peer name, with the auto-emitted `Transport::Data` and
//!   `Transport::AsDynTrait` runtime views.
//! * [`Conn`] wraps a `Transport::Data<'a, S, MemTransport<'a>>` and exposes
//!   only the transitions legal in the current phase: `authenticate`,
//!   `send_frame`, `grant_credits`, `begin_drain`, `flush_and_close`, and
//!   `into_transcript`.
//!
//! The opening imports demonstrate that `du_t3::std::*` never shadows Rust's
//! prelude `Vec`, `Option`, or `Result`: every type-level domain carries the
//! `T*` prefix, so the runtime code below uses the ordinary prelude names
//! unchanged.
//!
//! # A complete lifecycle
//!
//! ```
//! use du_t3::std::TNat;
//! use du_t3_example_protocol::Conn;
//!
//! type One = TNat::lit!(1);
//! type Two = TNat::lit!(2);
//!
//! let peer = String::from("peer.example");
//! let mut conn = Conn::connect(peer.as_str())
//!     .authenticate::<Two>("alice")
//!     .unwrap();
//! assert_eq!(conn.peer(), "peer.example");
//! assert_eq!(conn.remaining_credits(), 2);
//! conn.record_ping();
//! assert_eq!(conn.remaining_credits(), 2);
//!
//! let conn = conn.send_frame("hello").send_frame("world");
//! assert_eq!(conn.remaining_credits(), 0);
//! let conn = conn.grant_credits::<One>();
//! let conn = conn.send_frame("again");
//! let transcript = conn.begin_drain().flush_and_close().into_transcript();
//! assert_eq!(transcript, vec!["AUTH alice", "hello", "world", "again"]);
//! ```

du_t3::setup!();
use du_t3::std::*;

du_t3::program! {
    use TNat::Add is zfn;

    /// The four phases of the protocol lifecycle.
    zenum Phase {
        Handshake,
        Open,
        Draining,
        Closed,
    }

    /// The protocol state, indexed by its phase `P` and remaining `Credits`.
    ///
    /// The indices are what make the runtime transitions total: a handle is
    /// only `State::Ready<C>` while credits remain, and only `State::Done`
    /// once the drain completed.
    zenum State: <P: Phase::Value, Credits: TNat::Value> -> Type {
        Init => State::Value<P = Phase::Handshake, Credits = TNat::Zero>,
        Ready<C: TNat::Value> => State::Value<P = Phase::Open, Credits = C>,
        Closing<C: TNat::Value> => State::Value<P = Phase::Draining, Credits = C>,
        Done => State::Value<P = Phase::Closed, Credits = TNat::Zero>,
    }

    impl zenum State {
        /// Whether the handle may send a frame: only `Ready` with at least
        /// one credit. The nested match on `C` distinguishes `Zero` from
        /// `Succ<K>`.
        zfn CanSend<Self>: TBool::Value {
            use State::intro::*;
            match Self as State::Value<P: Phase::Value = Self::P, Credits: TNat::Value = Self::Credits> {
                Init => TBool::False,
                Ready<C: TNat::Value> => match C as TNat::Value {
                    TNat::Zero => TBool::False,
                    TNat::Succ<K: TNat::Value> => TBool::True,
                },
                Closing<C: TNat::Value> => TBool::False,
                Done => TBool::False,
            }
        }

        /// Whether the handle completed the close handshake.
        zfn IsClosed<Self>: TBool::Value {
            use State::intro::*;
            match Self as State::Value<P: Phase::Value = Self::P, Credits: TNat::Value = Self::Credits> {
                Init => TBool::False,
                Ready<C: TNat::Value> => TBool::False,
                Closing<C: TNat::Value> => TBool::False,
                Done => TBool::True,
            }
        }

        /// Computes the updated credit count after `Grant`: adds `Delta` on
        /// `Ready`, and preserves credits on `Init`, `Closing`, and `Done`.
        zfn GrantCredits<Self, Delta: TNat::Value>: TNat::Value {
            use State::intro::*;
            match Self as State::Value<P: Phase::Value = Self::P, Credits: TNat::Value = Self::Credits> {
                Init => TNat::Zero,
                Ready<C: TNat::Value> => TNat::Add<C, Delta>,
                Closing<C: TNat::Value> => C,
                Done => TNat::Zero,
            }
        }

        /// Replenishes `Delta` credits on a `Ready` handle; draining, handshake,
        /// and closed handles keep their phase and credit index unchanged.
        zfn Grant<Self, Delta: TNat::Value>: State::Value<P = Self::P, Credits = State::GrantCredits<Self, Delta>> {
            use State::intro::*;
            match Self as State::Value<P: Phase::Value = Self::P, Credits: TNat::Value = Self::Credits> {
                Init => Init,
                Ready<C: TNat::Value> => Ready<TNat::Add<C, Delta>>,
                Closing<C: TNat::Value> => Closing<C>,
                Done => Done,
            }
        }
    }

    /// A lifetime-parameterized transport record: the peer name is borrowed for
    /// `'a`, while frames and pings are owned runtime state.
    zstruct Transport<'a, S: State::Value> {
        /// The peer name borrowed for the connection's lifetime.
        fn peer(&self) -> &'a str;
        /// The number of frames pushed so far.
        fn sent_count(&self) -> usize;
        /// Appends one frame to the transport log.
        fn push_frame(&mut self, frame: String);
        /// The peer name and frame count, inherited by every witness.
        fn status(&self) -> String {
            format!("{} ({} frames)", self.peer(), self.sent_count())
        }
    }
}

/// An in-memory [`Transport`] witness: it borrows the peer name and owns the
/// frame log plus a ping counter.
pub struct MemTransport<'a> {
    peer: &'a str,
    frames: Vec<String>,
    pings: usize,
}

impl<'a> MemTransport<'a> {
    /// Creates an empty transport for `peer`.
    pub fn new(peer: &'a str) -> Self {
        Self {
            peer,
            frames: Vec::new(),
            pings: 0,
        }
    }

    /// Creates a transport that already holds `frames`.
    pub fn with_frames(peer: &'a str, frames: Vec<String>) -> Self {
        Self {
            peer,
            frames,
            pings: 0,
        }
    }

    /// The number of recorded pings.
    pub fn pings(&self) -> usize {
        self.pings
    }
}

impl<'a, S: State::Value> Transport::Interface<'a, S> for MemTransport<'a> {
    fn peer(&self) -> &'a str {
        self.peer
    }

    fn sent_count(&self) -> usize {
        self.frames.len()
    }

    fn push_frame(&mut self, frame: String) {
        self.frames.push(frame);
    }
}

/// A second [`Transport`] witness used to prove heterogeneous
/// `Transport::AsDynTrait<'a, S>` inspection: it keeps the peer and the frame
/// log but has no ping counter.
pub struct ReplayTransport<'a> {
    peer: &'a str,
    frames: Vec<String>,
}

impl<'a> ReplayTransport<'a> {
    /// Creates an empty replay transport for `peer`.
    pub fn new(peer: &'a str) -> Self {
        Self {
            peer,
            frames: Vec::new(),
        }
    }
}

impl<'a, S: State::Value> Transport::Interface<'a, S> for ReplayTransport<'a> {
    fn peer(&self) -> &'a str {
        self.peer
    }

    fn sent_count(&self) -> usize {
        self.frames.len()
    }

    fn push_frame(&mut self, frame: String) {
        self.frames.push(frame);
    }
}

/// A live connection handle whose type index `S` tracks the protocol phase and
/// the remaining credits.
///
/// The wrapped [`Transport::Data`] borrows the peer name for `'a`, so a
/// connection can never outlive the string it points at.
///
/// # Compile-time phase checking
///
/// A handshake-phase handle has no `send_frame` method at all:
///
/// ```compile_fail
/// use du_t3_example_protocol::Conn;
///
/// let conn = Conn::connect("peer.example");
/// let _ = conn.send_frame("too early");
/// ```
pub struct Conn<'a, S: State::Value>(Transport::Data<'a, S, MemTransport<'a>>);

impl<'a> Conn<'a, State::Init> {
    /// Opens a new connection in the `Handshake` phase with zero credits.
    pub fn connect(peer: &'a str) -> Self {
        Self(Transport::Data::new(MemTransport::new(peer)))
    }

    /// Authenticates the handshake, recording an `AUTH <token>` event and
    /// moving to `Ready<C>` with `C` credits.
    ///
    /// An empty token is rejected without moving the handle.
    pub fn authenticate<C: TNat::Value>(
        self,
        token: &str,
    ) -> Result<Conn<'a, State::Ready<C>>, &'static str>
    where
        Eval<C>: TNat::Reify,
    {
        if token.is_empty() {
            return Err("empty token");
        }
        let mut inner = self.0.into_inner();
        inner.frames.push(format!("AUTH {token}"));
        Ok(Conn(Transport::Data::new(inner)))
    }
}

impl<'a, S: State::Value> Conn<'a, S> {
    /// The borrowed peer name.
    pub fn peer(&self) -> &'a str {
        self.0.as_inner().peer
    }

    /// The number of pings recorded by [`Conn::record_ping`].
    pub fn pings(&self) -> usize {
        self.0.as_inner().pings
    }
}

du_t3::program! {
    extern TNat::Add is zfn;

    impl<'a, C: TNat::Value> Conn<'a, State::Ready<C>> {
        /// Records a ping without spending a credit.
        pub fn record_ping(&mut self) {
            self.0.as_inner_mut().pings += 1;
        }

        /// The number of credits left in the `Ready` phase.
        pub fn remaining_credits(&self) -> usize
        where
            Eval<C>: TNat::Reify,
        {
            TNat::to_usize::<C>()
        }

        /// Replenishes `Delta` credits through `TNat::Add`.
        pub fn grant_credits<Delta: TNat::Value>(
            self,
        ) -> Conn<'a, State::Ready<Eval<TNat::Add<C, Delta>>>>
        where
            TNat::Add<C, Delta>: TNat::Value,
        {
            Conn(Transport::Data::new(self.0.into_inner()))
        }

        /// Enters the `Draining` phase, carrying the remaining credits along.
        pub fn begin_drain(self) -> Conn<'a, State::Closing<C>> {
            Conn(Transport::Data::new(self.0.into_inner()))
        }
    }
}

impl<'a, C: TNat::Value> Conn<'a, State::Ready<TNat::Succ<C>>> {
    /// Sends one frame and spends exactly one credit: `Ready<Succ<C>>`
    /// becomes `Ready<C>`.
    ///
    /// # Compile-time credit checking
    ///
    /// A `Ready` handle at `TNat::Zero` has no `send_frame` method:
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_protocol::Conn;
    ///
    /// let conn = Conn::connect("peer.example")
    ///     .authenticate::<TNat::Zero>("alice")
    ///     .unwrap();
    /// let _ = conn.send_frame("no credits left");
    /// ```
    pub fn send_frame(mut self, payload: &str) -> Conn<'a, State::Ready<C>> {
        {
            let inner = self.0.as_inner_mut();
            inner.frames.push(payload.to_string());
        }
        Conn(Transport::Data::new(self.0.into_inner()))
    }
}

impl<'a, C: TNat::Value> Conn<'a, State::Closing<C>> {
    /// Flushes the frame log and completes the close handshake, moving to
    /// `Done`.
    pub fn flush_and_close(self) -> Conn<'a, State::Done> {
        Conn(Transport::Data::new(self.0.into_inner()))
    }
}

impl<'a> Conn<'a, State::Done> {
    /// Extracts the recorded transcript. Only a `Done` handle exposes it, so
    /// an open or draining connection cannot be read out.
    ///
    /// # Compile-time close checking
    ///
    /// A closed handle is not `Ready`, so it has no `send_frame` method:
    ///
    /// ```compile_fail
    /// use du_t3::std::TNat;
    /// use du_t3_example_protocol::Conn;
    ///
    /// let conn = Conn::connect("peer.example")
    ///     .authenticate::<TNat::Succ<TNat::Zero>>("alice")
    ///     .unwrap()
    ///     .begin_drain()
    ///     .flush_and_close();
    /// let _ = conn.send_frame("after close");
    /// ```
    pub fn into_transcript(self) -> Vec<String> {
        self.0.into_inner().frames
    }
}

/// Inspects a heterogeneous slice of lifetime-parameterized transports through
/// the auto-emitted object-safe [`Transport::AsDynTrait`].
pub fn inspect_transports<'a, S: State::Value>(
    items: &[&dyn Transport::AsDynTrait<'a, S>],
) -> Vec<String> {
    items.iter().map(|item| item.status()).collect()
}
