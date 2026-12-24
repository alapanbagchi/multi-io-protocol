//! Broker event-loop state, session registration, and command routing.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use mio_core::{Broker, OutgoingMessage};
use mio_overlay::{OverlayRenderer, OverlayStateStore};
use mio_proto::{
    Error as ProtoErrorMsg, ErrorCode, Hello, Message, Region, ShmInputRecord,
    DEFAULT_HEARTBEAT_MS, INVALID_ID,
};
use parking_lot::RwLock;
use tokio::sync::{mpsc, oneshot};

use crate::audit_sink::AuditFileSink;
use crate::runtime_commands::{now_ns, BrokerCommand, RegisterReply};
use crate::tray::SystemTray;

/// Runtime-side tracking for one registered session.
#[derive(Debug)]
pub(crate) struct SessionEntry {
    pub(crate) tx: mpsc::UnboundedSender<OutgoingMessage>,
    pub(crate) heartbeat_ms: u32,
    pub(crate) last_seen_ns: u64,
}

impl SessionEntry {
    pub(crate) fn is_expired(&self, now_ns: u64) -> bool {
        let timeout_ns = u64::from(self.heartbeat_ms)
            .saturating_mul(3)
            .saturating_mul(1_000_000);
        now_ns.saturating_sub(self.last_seen_ns) > timeout_ns
    }
}

/// Owns the broker, routing table, shared topology, audit sink, and tray.
pub(crate) struct BrokerEventLoop {
    pub(crate) broker: Broker,
    pub(crate) sessions: HashMap<u32, SessionEntry>,
    pub(crate) seat_owners: HashMap<u32, u32>,
    pub(crate) regions: Arc<RwLock<Vec<Region>>>,
    pub(crate) overlay_store: Arc<OverlayStateStore>,
    pub(crate) overlay_renderer: Arc<dyn OverlayRenderer>,
    pub(crate) drain_shm: Arc<dyn Fn() -> Vec<(u32, ShmInputRecord)> + Send + Sync>,
    pub(crate) shm_active: bool,
    pub(crate) audit_sink: Option<AuditFileSink>,
    pub(crate) overlay_hidden: bool,
    pub(crate) tray: Option<SystemTray>,
}

impl fmt::Debug for BrokerEventLoop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BrokerEventLoop")
            .field("broker", &self.broker)
            .field("sessions", &self.sessions.len())
            .field("seats", &self.seat_owners.len())
            .field("shm_active", &self.shm_active)
            .finish_non_exhaustive()
    }
}

impl BrokerEventLoop {
    pub(crate) fn new(
        broker: Broker,
        regions: Arc<RwLock<Vec<Region>>>,
        overlay_store: Arc<OverlayStateStore>,
        overlay_renderer: Arc<dyn OverlayRenderer>,
        drain_shm: Arc<dyn Fn() -> Vec<(u32, ShmInputRecord)> + Send + Sync>,
        audit_sink: Option<AuditFileSink>,
        tray: Option<SystemTray>,
    ) -> Self {
        Self {
            broker,
            sessions: HashMap::new(),
            seat_owners: HashMap::new(),
            regions,
            overlay_store,
            overlay_renderer,
            drain_shm,
            shm_active: false,
            audit_sink,
            overlay_hidden: false,
            tray,
        }
    }

    pub(crate) fn handle_command(&mut self, command: BrokerCommand) {
        match command {
            BrokerCommand::RegisterSession {
                req_seq,
                hello,
                tx,
                reply,
            } => self.register_session(req_seq, hello, tx, reply),
            BrokerCommand::ClientMessage {
                session_id,
                req_seq,
                message,
            } => self.handle_client_message(session_id, req_seq, message),
            BrokerCommand::ClientDisconnected { session_id } => self.disconnect_session(session_id),
        }
    }

    fn register_session(
        &mut self,
        req_seq: u32,
        hello: Hello,
        tx: mpsc::UnboundedSender<OutgoingMessage>,
        reply: oneshot::Sender<RegisterReply>,
    ) {
        let now = now_ns();
        let heartbeat_ms = if hello.heartbeat_ms == 0 {
            DEFAULT_HEARTBEAT_MS
        } else {
            hello.heartbeat_ms
        };
        let (session_id, outgoing) = self.broker.register_session(req_seq, hello, now);
        let Some(session_id) = session_id else {
            let error = outgoing.into_iter().next().unwrap_or_else(|| {
                OutgoingMessage::response(
                    INVALID_ID,
                    req_seq,
                    Message::Error(ProtoErrorMsg {
                        ref_seq_id: req_seq,
                        error_code: ErrorCode::Unauthorized,
                        seat_id: INVALID_ID,
                        message: "invalid auth token".to_owned(),
                    }),
                )
            });
            let _ = reply.send(Err(error));
            return;
        };
        self.sessions.insert(
            session_id,
            SessionEntry {
                tx,
                heartbeat_ms,
                last_seen_ns: now,
            },
        );
        self.route(outgoing);
        if reply.send(Ok(session_id)).is_err() {
            let _ = self.broker.disconnect_session(session_id);
            self.sessions.remove(&session_id);
            self.remove_owned_seats(session_id);
        }
    }

    fn handle_client_message(&mut self, session_id: u32, req_seq: u32, message: Message) {
        let now = now_ns();
        if let Some(entry) = self.sessions.get_mut(&session_id) {
            entry.last_seen_ns = now;
        }
        let goodbye = matches!(message, Message::Goodbye(_));
        let destroyed_seat = match &message {
            Message::DestroySeat(req) => Some(req.seat_id),
            _ => None,
        };
        let outgoing = self
            .broker
            .handle_message(session_id, req_seq, message, now);
        self.route(outgoing);
        if let Some(seat_id) = destroyed_seat {
            self.seat_owners.remove(&seat_id);
        }
        if goodbye {
            self.disconnect_session(session_id);
        }
    }

    pub(crate) fn disconnect_session(&mut self, session_id: u32) {
        let outgoing = self.broker.disconnect_session(session_id);
        self.sessions.remove(&session_id);
        self.remove_owned_seats(session_id);
        self.route(outgoing);
    }

    pub(crate) fn remove_owned_seats(&mut self, session_id: u32) {
        self.seat_owners.retain(|_, owner| *owner != session_id);
    }
}
