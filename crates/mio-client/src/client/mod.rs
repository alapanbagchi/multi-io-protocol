//! Generic synchronous MIO client with asynchronous event queueing.

mod ops;

use std::collections::VecDeque;
use std::process;
use std::time::{Duration, Instant};

use mio_proto::{
    Envelope, Hello, HelloAck, Message, OsKind, CAP_ALL, DEFAULT_HEARTBEAT_MS,
    DEFAULT_WINDOWS_PIPE, FLAG_EXPECT_ACK, FLAG_IS_EVENT,
};

use crate::error::ClientError;
use crate::framing::{read_envelope, write_envelope, FrameStream};
use crate::NamedPipeStream;

/// Configuration used to establish a MIO client session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    /// Named pipe or transport endpoint.
    pub endpoint: String,
    /// Human-readable client name sent in `Hello`.
    pub client_name: String,
    /// Capability bitmask requested during handshake.
    pub requested_caps: u64,
    /// Requested heartbeat interval in milliseconds.
    pub heartbeat_ms: u32,
    /// Optional local authentication token bytes.
    pub auth_token: Vec<u8>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_WINDOWS_PIPE.to_owned(),
            client_name: "mio-client".to_owned(),
            requested_caps: CAP_ALL,
            heartbeat_ms: DEFAULT_HEARTBEAT_MS,
            auth_token: Vec::new(),
        }
    }
}

/// Synchronous MIO IPC client over a generic bidirectional stream.
#[derive(Debug)]
pub struct MioClient<S = NamedPipeStream> {
    stream: S,
    next_seq: u32,
    session_id: u32,
    hello_ack: HelloAck,
    pending_events: VecDeque<Envelope>,
    started_at: Instant,
}

#[cfg(windows)]
impl MioClient<NamedPipeStream> {
    /// Connects to the configured Windows Named Pipe and performs the handshake.
    pub fn connect(config: ClientConfig) -> Result<Self, ClientError> {
        let stream = NamedPipeStream::connect(&config.endpoint)?;
        Self::connect_with_stream(stream, config)
    }
}

impl<S: FrameStream> MioClient<S> {
    /// Wraps an already-connected stream and performs the `Hello` handshake.
    pub fn connect_with_stream(stream: S, config: ClientConfig) -> Result<Self, ClientError> {
        let placeholder = HelloAck {
            session_id: 0,
            daemon_version: String::new(),
            os_kind: OsKind::Windows,
            granted_caps: 0,
            heartbeat_ms: config.heartbeat_ms,
        };
        let hello = Hello {
            client_name: config.client_name.clone(),
            client_pid: process::id(),
            requested_caps: config.requested_caps,
            heartbeat_ms: config.heartbeat_ms,
            auth_token: config.auth_token.clone(),
        };

        let mut client = Self {
            stream,
            next_seq: 1,
            session_id: 0,
            hello_ack: placeholder,
            pending_events: VecDeque::new(),
            started_at: Instant::now(),
        };
        let ack = client.request_expect(Message::Hello(hello), "HelloAck", |msg| match msg {
            Message::HelloAck(ack) => Some(ack),
            _ => None,
        })?;
        client.session_id = ack.session_id;
        client.hello_ack = ack;
        Ok(client)
    }

    /// Returns the negotiated handshake acknowledgement.
    #[must_use]
    pub fn hello_ack(&self) -> &HelloAck {
        &self.hello_ack
    }

    /// Returns the daemon-assigned session identifier.
    #[must_use]
    pub fn session_id(&self) -> u32 {
        self.session_id
    }

    fn request(&mut self, message: Message) -> Result<Envelope, ClientError> {
        let seq_id = self.allocate_seq();
        let timestamp_ns = self.timestamp_ns();
        write_envelope(
            &mut self.stream,
            seq_id,
            FLAG_EXPECT_ACK,
            timestamp_ns,
            &message,
        )?;
        self.await_response(seq_id)
    }

    fn request_expect<T>(
        &mut self,
        message: Message,
        expected: &'static str,
        convert: impl FnOnce(Message) -> Option<T>,
    ) -> Result<T, ClientError> {
        let env = self.request(message)?;
        let actual = env.message.opcode();
        convert(env.message).ok_or_else(|| {
            ClientError::UnexpectedResponse(format!(
                "expected {expected}, got opcode 0x{actual:04X}"
            ))
        })
    }

    fn send_oneway(&mut self, message: Message) -> Result<(), ClientError> {
        let seq_id = self.allocate_seq();
        let timestamp_ns = self.timestamp_ns();
        write_envelope(&mut self.stream, seq_id, 0, timestamp_ns, &message)
    }

    fn await_response(&mut self, seq_id: u32) -> Result<Envelope, ClientError> {
        loop {
            let env = read_envelope(&mut self.stream)?;
            if let Message::Error(err) = &env.message {
                return Err(ClientError::DaemonError(
                    err.error_code,
                    err.message.clone(),
                ));
            }
            if is_event_message(&env.message) || (env.header.flags & FLAG_IS_EVENT) != 0 {
                self.pending_events.push_back(env);
                continue;
            }
            if env.header.seq_id != seq_id {
                return Err(ClientError::UnexpectedResponse(format!(
                    "expected response for seq {seq_id}, got seq {} (opcode 0x{:04X})",
                    env.header.seq_id,
                    env.message.opcode()
                )));
            }
            return Ok(env);
        }
    }

    fn allocate_seq(&mut self) -> u32 {
        let seq = self.next_seq;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        seq
    }

    fn timestamp_ns(&self) -> u64 {
        u64::try_from(self.started_at.elapsed().as_nanos()).unwrap_or(u64::MAX)
    }
}

impl<S: FrameStream + 'static> MioClient<S> {
    /// Drains queued asynchronous events, then polls the transport up to `timeout_ms`.
    pub fn poll_event(&mut self, timeout_ms: u32) -> Result<Option<Message>, ClientError> {
        if let Some(env) = self.pending_events.pop_front() {
            return Ok(Some(env.message));
        }

        #[cfg(windows)]
        if (&self.stream as &dyn std::any::Any).is::<NamedPipeStream>() {
            return self.poll_pipe(timeout_ms);
        }

        #[cfg(not(windows))]
        let _ = timeout_ms;
        Ok(None)
    }

    #[cfg(windows)]
    fn poll_pipe(&mut self, timeout_ms: u32) -> Result<Option<Message>, ClientError> {
        let deadline = Instant::now() + Duration::from_millis(u64::from(timeout_ms));
        loop {
            let ready = match (&self.stream as &dyn std::any::Any).downcast_ref::<NamedPipeStream>()
            {
                Some(pipe) => pipe.try_poll_available()?,
                None => return Ok(None),
            };
            if ready {
                let env = read_envelope(&mut self.stream)?;
                return Ok(Some(env.message));
            }
            if Instant::now() >= deadline {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn is_event_message(message: &Message) -> bool {
    matches!(
        message,
        Message::HumanActivity(_)
            | Message::SeatYield(_)
            | Message::SeatResume(_)
            | Message::DeliveryTierChanged(_)
            | Message::PolicyBlocked(_)
            | Message::EmergencyStop
            | Message::WorkspaceTopologyChanged(_)
    )
}
