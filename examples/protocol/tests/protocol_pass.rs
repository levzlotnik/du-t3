//! Runtime and type-level integration tests for the credit-/phase-indexed
//! protocol showcase. Uses only the `du-t3` facade plus the example crate
//! itself, and carries no crate-level lint allowances.

du_t3::setup!();
use du_t3::std::{TBool, TNat};
use du_t3_example_protocol::*;

/// Definitional equality assertion helper.
fn assert_defeq<L: IsDefEq<R>, R: HasEval>() {}

type Zero = TNat::Zero;
type One = TNat::lit!(1);
type Two = TNat::lit!(2);
type Three = TNat::lit!(3);

#[test]
fn state_operations_compute_over_phase_and_credits() {
    assert_defeq::<State::CanSend<State::Init>, TBool::False>();
    assert_defeq::<State::CanSend<State::Ready<Two>>, TBool::True>();
    assert_defeq::<State::CanSend<State::Ready<One>>, TBool::True>();
    assert_defeq::<State::CanSend<State::Ready<Zero>>, TBool::False>();
    assert_defeq::<State::CanSend<State::Closing<Two>>, TBool::False>();
    assert_defeq::<State::CanSend<State::Done>, TBool::False>();

    assert_defeq::<State::IsClosed<State::Done>, TBool::True>();
    assert_defeq::<State::IsClosed<State::Init>, TBool::False>();
    assert_defeq::<State::IsClosed<State::Ready<Two>>, TBool::False>();
    assert_defeq::<State::IsClosed<State::Closing<One>>, TBool::False>();

    assert_defeq::<State::Grant<State::Init, Two>, State::Init>();
    assert_defeq::<State::Grant<State::Ready<One>, Two>, State::Ready<Three>>();
    assert_defeq::<State::Grant<State::Closing<Two>, One>, State::Closing<Two>>();
    assert_defeq::<State::Grant<State::Done, One>, State::Done>();
}

#[test]
fn atb_index_projections() {
    assert_defeq::<<State::Init as State::Intro>::P, Phase::Handshake>();
    assert_defeq::<<State::Init as State::Intro>::Credits, Zero>();
    assert_defeq::<<State::Ready<Two> as State::Intro>::P, Phase::Open>();
    assert_defeq::<<State::Ready<Two> as State::Intro>::Credits, Two>();
    assert_defeq::<<State::Closing<One> as State::Intro>::P, Phase::Draining>();
    assert_defeq::<<State::Closing<One> as State::Intro>::Credits, One>();
    assert_defeq::<<State::Done as State::Intro>::P, Phase::Closed>();
    assert_defeq::<<State::Done as State::Intro>::Credits, Zero>();
}

#[test]
fn lifecycle_transcript_and_borrowed_peer() {
    let peer = String::from("peer.example");

    let rejected = Conn::connect(peer.as_str()).authenticate::<Two>("");
    assert_eq!(rejected.err(), Some("empty token"));

    let mut conn = Conn::connect(peer.as_str())
        .authenticate::<Two>("alice")
        .expect("a non-empty token authenticates");
    assert_eq!(conn.peer(), peer.as_str());
    assert_eq!(conn.remaining_credits(), 2);
    assert_eq!(conn.pings(), 0);

    conn.record_ping();
    assert_eq!(conn.pings(), 1);
    assert_eq!(conn.remaining_credits(), 2);

    let conn = conn.send_frame("hello");
    assert_eq!(conn.remaining_credits(), 1);
    let conn = conn.send_frame("world");
    assert_eq!(conn.remaining_credits(), 0);

    let conn = conn.grant_credits::<One>();
    assert_eq!(conn.remaining_credits(), 1);
    let conn = conn.send_frame("again");
    assert_eq!(conn.remaining_credits(), 0);

    let transcript = conn.begin_drain().flush_and_close().into_transcript();
    assert_eq!(transcript, vec!["AUTH alice", "hello", "world", "again"]);
    assert_eq!(peer, "peer.example");
}

#[test]
fn heterogeneous_transport_inspection() {
    let peer_a = String::from("alpha");
    let peer_b = String::from("beta");

    let first: Transport::Data<'_, State::Ready<Two>, MemTransport<'_>> =
        Transport::Data::new(MemTransport::with_frames(
            peer_a.as_str(),
            vec![String::from("f1")],
        ));
    let second: Transport::Data<'_, State::Ready<Two>, ReplayTransport<'_>> =
        Transport::Data::new(ReplayTransport::new(peer_b.as_str()));

    let views: [&dyn Transport::AsDynTrait<'_, State::Ready<Two>>; 2] = [&first, &second];
    assert_eq!(
        inspect_transports(&views),
        vec![
            String::from("alpha (1 frames)"),
            String::from("beta (0 frames)"),
        ]
    );
}
