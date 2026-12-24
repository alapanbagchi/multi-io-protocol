//! Broker handlers for session handshake, reaping, and disconnection.

use mio_proto::{Hello, HelloAck, Message, DEFAULT_HEARTBEAT_MS, INVALID_ID};

use super::helpers::next_id;
use super::{error_message, Broker, OutgoingMessage};
use crate::error::CoreError;
use crate::session::SessionState;

impl Broker {
    /// Registers a new session from a `Hello` handshake.
    pub fn register_session(
        &mut self,
        req_seq: u32,
        hello: Hello,
        now_ns: u64,
    ) -> (Option<u32>, Vec<OutgoingMessage>) {
        if let Some(expected) = &self.config.expected_auth_token {
            if !constant_time_eq(expected, &hello.auth_token) {
                let err = CoreError::Unauthorized("invalid auth token".to_owned());
                return (
                    None,
                    vec![error_message(INVALID_ID, req_seq, INVALID_ID, &err)],
                );
            }
        }
        let session_id = next_id(&mut self.next_session_id);
        let granted_caps = hello.requested_caps & self.backend.daemon_capabilities();
        let heartbeat_ms = if hello.heartbeat_ms == 0 {
            DEFAULT_HEARTBEAT_MS
        } else {
            hello.heartbeat_ms
        };
        let session = SessionState::new(
            session_id,
            hello.client_name,
            hello.client_pid,
            granted_caps,
            heartbeat_ms,
            now_ns,
        );
        self.sessions.insert(session_id, session);
        let ack = HelloAck {
            session_id,
            daemon_version: self.config.daemon_version.clone(),
            os_kind: self.backend.os_kind(),
            granted_caps,
            heartbeat_ms,
        };
        let message = OutgoingMessage::response(session_id, req_seq, Message::HelloAck(ack));
        (Some(session_id), vec![message])
    }

    pub(super) fn handle_goodbye(&mut self, session_id: u32) -> Vec<OutgoingMessage> {
        self.disconnect_session(session_id)
    }

    pub(super) fn reap_expired_sessions(&mut self, now_ns: u64) -> Vec<OutgoingMessage> {
        let mut out = Vec::new();
        let expired: Vec<u32> = self
            .sessions
            .values()
            .filter(|session| session.is_expired(now_ns))
            .map(|session| session.session_id)
            .collect();
        for session_id in expired {
            out.extend(self.disconnect_session(session_id));
        }
        out
    }

    /// Tears down a session and all seats it owns.
    pub fn disconnect_session(&mut self, session_id: u32) -> Vec<OutgoingMessage> {
        let Some(session) = self.sessions.remove(&session_id) else {
            return Vec::new();
        };
        for seat_id in session.seat_ids {
            self.teardown_seat(seat_id);
        }
        Vec::new()
    }
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    let mut diff = left.len() ^ right.len();
    let max_len = left.len().max(right.len());
    for index in 0..max_len {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        diff |= usize::from(a ^ b);
    }
    diff == 0
}
