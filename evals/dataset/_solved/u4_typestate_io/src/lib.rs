//! Borrowed typestate I/O client over a mock byte transport.
//!
//! `Conn<'a, State>` borrows a [`ByteTransport`] and only exposes operations
//! valid in its current protocol state. `handshake`, `authenticate`,
//! `send_framed`, `recv_framed`, and `close` consume or advance the typestate.

#![forbid(unsafe_code)]

use core::marker::PhantomData;

du_t3::setup!();
use du_t3::std::TBool;

/// Transport-level I/O failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoError {
    /// The transport ended before a complete frame arrived.
    UnexpectedEof,
    /// The peer rejected the handshake magic.
    BadHandshake,
    /// The peer rejected the authentication token.
    AuthRejected,
    /// A frame length did not fit the protocol's `u16` prefix.
    FrameTooLarge,
}

/// A minimal byte transport used by the typestate client.
pub trait ByteTransport {
    /// Write every byte in `bytes`.
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), IoError>;
    /// Read exactly `buf.len()` bytes.
    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), IoError>;
}

/// A scripted in-memory transport for tests.
#[derive(Clone, Debug, Default)]
pub struct MockTransport {
    rx: Vec<u8>,
    read_pos: usize,
    tx: Vec<u8>,
}

impl MockTransport {
    /// Create a transport that will yield `rx` on reads.
    pub fn new(rx: Vec<u8>) -> Self {
        Self {
            rx,
            read_pos: 0,
            tx: Vec::new(),
        }
    }

    /// Bytes written by the client.
    pub fn written(&self) -> &[u8] {
        &self.tx
    }
}

impl ByteTransport for MockTransport {
    fn write_all(&mut self, bytes: &[u8]) -> Result<(), IoError> {
        self.tx.extend_from_slice(bytes);
        Ok(())
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        let end = self.read_pos.checked_add(buf.len()).ok_or(IoError::UnexpectedEof)?;
        if end > self.rx.len() {
            return Err(IoError::UnexpectedEof);
        }
        buf.copy_from_slice(&self.rx[self.read_pos..end]);
        self.read_pos = end;
        Ok(())
    }
}

du_t3::program! {
    /// Protocol states.
    zenum ConnState {
        Disconnected,
        Connected,
        Authenticated,
        Closed,
    }

    impl zenum ConnState {
        /// Whether this state may send application frames.
        zfn CanSend<Self>: TBool::Value {
            use ConnState::intro::*;
            match Self {
                Disconnected => TBool::False,
                Connected => TBool::False,
                Authenticated => TBool::True,
                Closed => TBool::False,
            }
        }

        /// Whether this state may receive application frames.
        zfn CanRecv<Self>: TBool::Value {
            use ConnState::intro::*;
            match Self {
                Disconnected => TBool::False,
                Connected => TBool::False,
                Authenticated => TBool::True,
                Closed => TBool::False,
            }
        }
    }

    impl<'a> Conn<'a, ConnState::Disconnected> {
        /// Create a disconnected client over `transport`.
        pub fn new(transport: &'a mut dyn ByteTransport) -> Self {
            Self {
                transport,
                _state: PhantomData,
            }
        }

        /// Perform the protocol handshake.
        pub fn handshake(self) -> Result<Conn<'a, ConnState::Connected>, IoError> {
            self.transport.write_all(&[0x48, 0x49])?;
            let mut ack = [0u8; 2];
            self.transport.read_exact(&mut ack)?;
            if ack != *b"OK" {
                return Err(IoError::BadHandshake);
            }
            Ok(Conn {
                transport: self.transport,
                _state: PhantomData,
            })
        }
    }

    impl<'a> Conn<'a, ConnState::Connected> {
        /// Authenticate with a length-prefixed token.
        ///
        /// Authenticating before the handshake fails to compile:
        /// ```compile_fail
        /// use du_t3_ds_u4_typestate_io::{Conn, MockTransport};
        /// let mut transport = MockTransport::new(Vec::new());
        /// let conn = Conn::new(&mut transport);
        /// let _ = conn.authenticate(b"token");
        /// ```
        pub fn authenticate(
            self,
            token: &[u8],
        ) -> Result<Conn<'a, ConnState::Authenticated>, IoError> {
            let len = u8::try_from(token.len()).map_err(|_| IoError::FrameTooLarge)?;
            self.transport.write_all(&[len])?;
            self.transport.write_all(token)?;
            let mut ack = [0u8; 1];
            self.transport.read_exact(&mut ack)?;
            if ack[0] != 1 {
                return Err(IoError::AuthRejected);
            }
            Ok(Conn {
                transport: self.transport,
                _state: PhantomData,
            })
        }
    }

    impl<'a, S: ConnState::Value> Conn<'a, S> {
        /// Send a length-prefixed application frame.
        ///
        /// Sending before authentication fails to compile:
        /// ```compile_fail
        /// use du_t3_ds_u4_typestate_io::{ByteTransport, Conn, MockTransport};
        /// let mut transport = MockTransport::new(vec![0x4f, 0x4b]);
        /// let conn = Conn::new(&mut transport).handshake().unwrap();
        /// let mut conn = conn;
        /// conn.send_framed(b"ping").unwrap();
        /// ```
        pub fn send_framed(&mut self, payload: &[u8]) -> Result<(), IoError>
        where
            ConnState::CanSend<S> := TBool::True,
        {
            let len = u16::try_from(payload.len()).map_err(|_| IoError::FrameTooLarge)?;
            self.transport.write_all(&len.to_be_bytes())?;
            self.transport.write_all(payload)
        }

        /// Receive a length-prefixed application frame.
        pub fn recv_framed(&mut self) -> Result<Vec<u8>, IoError>
        where
            ConnState::CanRecv<S> := TBool::True,
        {
            let mut len = [0u8; 2];
            self.transport.read_exact(&mut len)?;
            let len = u16::from_be_bytes(len) as usize;
            let mut payload = vec![0u8; len];
            self.transport.read_exact(&mut payload)?;
            Ok(payload)
        }

        /// Close the connection.
        pub fn close(self) -> Result<(), IoError> {
            self.transport.write_all(&[0xFF])
        }
    }
}

/// A borrowed connection in protocol state `S`.
pub struct Conn<'a, S: ConnState::Value> {
    transport: &'a mut dyn ByteTransport,
    _state: PhantomData<fn() -> S>,
}

/// The protocol state domain's type former.
pub type AnyState = ConnState::AsType;