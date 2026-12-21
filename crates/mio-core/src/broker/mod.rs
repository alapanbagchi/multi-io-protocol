//! Core broker: owns sessions, seats, leases, policy checks, arbitration, and audit.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use mio_proto::{Message, INVALID_ID};

use crate::arbitrator::{ArbitratorConfig, HumanArbitrator};
use crate::audit::{AuditEntry, AuditLog};
use crate::backend::{OverlaySink, PlatformBackend};
use crate::error::CoreError;
use crate::lease::LeaseManager;
use crate::policy::{PolicyConfig, PolicyGuard};
use crate::rate_limit::RateLimitConfig;
use crate::region_lock::RegionLockManager;
use crate::seat::SeatState;
use crate::session::SessionState;

mod arbitration;
mod dispatch;
mod helpers;
mod inspect;
mod seat;
mod session;
mod swarm;
mod workspace;

/// One queued outgoing message addressed to a client session.
#[derive(Debug, Clone, PartialEq)]
pub struct OutgoingMessage {
    /// Destination session handle.
    pub session_id: u32,
    /// Request sequence echoed for responses; zero for events.
    pub ref_seq_id: u32,
    /// Whether this message is an asynchronous event.
    pub is_event: bool,
    /// Protocol message payload.
    pub message: Message,
}

impl OutgoingMessage {
    /// Creates a response message.
    #[must_use]
    pub const fn response(session_id: u32, ref_seq_id: u32, message: Message) -> Self {
        Self {
            session_id,
            ref_seq_id,
            is_event: false,
            message,
        }
    }

    /// Creates an asynchronous event message.
    #[must_use]
    pub const fn event(session_id: u32, message: Message) -> Self {
        Self {
            session_id,
            ref_seq_id: 0,
            is_event: true,
            message,
        }
    }
}

/// Broker subsystem configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokerConfig {
    /// Daemon version string echoed in `HelloAck`.
    pub daemon_version: String,
    /// Policy guard configuration.
    pub policy: PolicyConfig,
    /// Human-first arbitration configuration.
    pub arbitrator: ArbitratorConfig,
    /// Per-seat rate limit quotas.
    pub rate_limit: RateLimitConfig,
    /// Maximum number of audit entries retained.
    pub audit_capacity: usize,
    /// Whether audit summaries redact typed text and keystroke usages.
    pub privacy_redact: bool,
    /// Optional expected local auth token; when set, `Hello` must match it.
    pub expected_auth_token: Option<Vec<u8>>,
}

impl Default for BrokerConfig {
    fn default() -> Self {
        Self {
            daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
            policy: PolicyConfig::default(),
            arbitrator: ArbitratorConfig::default(),
            rate_limit: RateLimitConfig::default(),
            audit_capacity: 1024,
            privacy_redact: true,
            expected_auth_token: None,
        }
    }
}

/// Central state machine driving the MIO daemon core.
pub struct Broker {
    config: BrokerConfig,
    sessions: HashMap<u32, SessionState>,
    seats: HashMap<u32, SeatState>,
    blocked_reasons: HashMap<u32, mio_proto::PolicyReason>,
    leases: LeaseManager,
    region_locks: RegionLockManager,
    policy: PolicyGuard,
    arbitrator: HumanArbitrator,
    audit: AuditLog,
    backend: Arc<dyn PlatformBackend>,
    overlay: Arc<dyn OverlaySink>,
    next_session_id: u32,
    next_seat_id: u32,
}

impl fmt::Debug for Broker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Broker")
            .field("config", &self.config)
            .field("sessions", &self.sessions.len())
            .field("seats", &self.seats.len())
            .field("leases", &self.leases)
            .field("region_locks", &self.region_locks)
            .field("arbitrator", &self.arbitrator)
            .field("audit", &self.audit)
            .finish_non_exhaustive()
    }
}

impl Broker {
    /// Creates a broker with backend and overlay sinks.
    #[must_use]
    pub fn new(
        config: BrokerConfig,
        backend: Arc<dyn PlatformBackend>,
        overlay: Arc<dyn OverlaySink>,
    ) -> Self {
        let policy = PolicyGuard::new(config.policy.clone());
        let arbitrator = HumanArbitrator::new(config.arbitrator);
        let audit = AuditLog::new(config.audit_capacity, config.privacy_redact);
        Self {
            config,
            sessions: HashMap::new(),
            seats: HashMap::new(),
            blocked_reasons: HashMap::new(),
            leases: LeaseManager::new(),
            region_locks: RegionLockManager::new(),
            policy,
            arbitrator,
            audit,
            backend,
            overlay,
            next_session_id: 1,
            next_seat_id: 1,
        }
    }

    /// Handles one inbound protocol message from a session.
    pub fn handle_message(
        &mut self,
        session_id: u32,
        req_seq: u32,
        msg: Message,
        now_ns: u64,
    ) -> Vec<OutgoingMessage> {
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return Vec::new();
        };
        session.last_seen_ns = now_ns;

        match msg {
            Message::Ping(ping) => {
                let pong = mio_proto::Pong {
                    nonce: ping.nonce,
                    daemon_time_ns: now_ns,
                };
                vec![OutgoingMessage::response(
                    session_id,
                    req_seq,
                    Message::Pong(pong),
                )]
            }
            Message::Goodbye(_) => self.handle_goodbye(session_id),
            Message::ListWorkspaces => self.handle_list_workspaces(session_id, req_seq),
            Message::ListWindows(req) => {
                self.handle_list_windows(session_id, req_seq, req.workspace_id)
            }
            Message::InspectWindow(req) => self.handle_inspect_window(session_id, req_seq, req),
            Message::CreateSeat(req) => self.handle_create_seat(session_id, req_seq, req, now_ns),
            Message::DestroySeat(req) => self.handle_destroy_seat(session_id, req_seq, req),
            Message::BindTarget(req) => self.handle_bind_target(session_id, req_seq, req),
            Message::TransferLease(req) => self.handle_transfer_lease(session_id, req_seq, req),
            Message::AcquireRegionLock(req) => {
                self.handle_acquire_region_lock(session_id, req_seq, req)
            }
            Message::ConfigureOverlay(req) => {
                self.handle_configure_overlay(session_id, req_seq, req)
            }
            Message::SubmitFrame(req) => {
                self.handle_submit_frame(session_id, req_seq, req.frame, now_ns)
            }
            Message::Hello(_) => {
                let err = CoreError::InvalidPayload("duplicate Hello".to_owned());
                vec![error_message(session_id, req_seq, INVALID_ID, &err)]
            }
            Message::CaptureTarget(req) => self.handle_capture_target(session_id, req_seq, req),
            Message::OpenShmRing(req) => self.handle_open_shm_ring(session_id, req_seq, req),
            Message::CreateWorkspace(req) => self.handle_create_workspace(session_id, req_seq, req),
            Message::DestroyWorkspace(req) => {
                self.handle_destroy_workspace(session_id, req_seq, req)
            }
            Message::ResumeEmergencyStop => self.reset_emergency_stop(),
            _ => Self::unexpected_direction(session_id, req_seq),
        }
    }

    /// Returns recorded audit entries oldest-first.
    #[must_use]
    pub fn audit_entries(&self) -> Vec<AuditEntry> {
        self.audit.entries()
    }
}

fn error_message(session_id: u32, req_seq: u32, seat_id: u32, err: &CoreError) -> OutgoingMessage {
    let wire = mio_proto::Error {
        ref_seq_id: req_seq,
        error_code: err.error_code(),
        seat_id,
        message: err.to_string(),
    };
    OutgoingMessage::response(session_id, req_seq, Message::Error(wire))
}
