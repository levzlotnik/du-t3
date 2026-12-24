//! Runtime tests for the borrowed typestate client.

du_t3::setup!();
use du_t3::std::TBool;
use du_t3_ds_u4_typestate_io::*;

#[test]
fn capability_gates_are_type_level() {
    assert_defeq::<ConnState::CanSend<ConnState::Authenticated>, TBool::True>();
    assert_defeq::<ConnState::CanSend<ConnState::Connected>, TBool::False>();
    assert_defeq::<ConnState::CanRecv<ConnState::Authenticated>, TBool::True>();
    assert_defeq::<ConnState::CanRecv<ConnState::Disconnected>, TBool::False>();
}

#[test]
fn full_handshake_auth_frame_roundtrip() {
    let mut rx = vec![0x4f, 0x4b, 1];
    rx.extend_from_slice(&4u16.to_be_bytes());
    rx.extend_from_slice(b"pong");
    let mut transport = MockTransport::new(rx);

    let conn = Conn::new(&mut transport);
    let conn = conn.handshake().unwrap();
    let mut conn = conn.authenticate(b"secret").unwrap();
    conn.send_framed(b"ping").unwrap();
    let reply = conn.recv_framed().unwrap();
    assert_eq!(reply, b"pong");
    conn.close().unwrap();

    let mut expected = vec![0x48, 0x49, 6];
    expected.extend_from_slice(b"secret");
    expected.extend_from_slice(&4u16.to_be_bytes());
    expected.extend_from_slice(b"ping");
    expected.push(0xFF);
    assert_eq!(transport.written(), expected.as_slice());
}

#[test]
fn handshake_and_auth_failures_are_reported() {
    let mut bad_handshake = MockTransport::new(vec![0x00, 0x00]);
    let err = match Conn::new(&mut bad_handshake).handshake() {
        Ok(_) => panic!("handshake should have failed"),
        Err(err) => err,
    };
    assert_eq!(err, IoError::BadHandshake);

    let mut bad_auth = MockTransport::new(vec![0x4f, 0x4b, 0]);
    let conn = Conn::new(&mut bad_auth).handshake().unwrap();
    let err = match conn.authenticate(b"nope") {
        Ok(_) => panic!("authentication should have failed"),
        Err(err) => err,
    };
    assert_eq!(err, IoError::AuthRejected);
}