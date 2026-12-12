//! Per-session state tracked by the broker.

/// Runtime state for one authenticated client session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionState {
    /// Session handle.
    pub session_id: u32,
    /// Human-readable client name.
    pub client_name: String,
    /// Client process identifier.
    pub client_pid: u32,
    /// Capability bitmask granted to the session.
    pub granted_caps: u64,
    /// Negotiated heartbeat interval in milliseconds.
    pub heartbeat_ms: u32,
    /// Last monotonic timestamp at which any message was received.
    pub last_seen_ns: u64,
    /// Seats owned by this session.
    pub seat_ids: Vec<u32>,
}

impl SessionState {
    /// Creates a session state record.
    #[must_use]
    pub fn new(
        session_id: u32,
        client_name: String,
        client_pid: u32,
        granted_caps: u64,
        heartbeat_ms: u32,
        last_seen_ns: u64,
    ) -> Self {
        Self {
            session_id,
            client_name,
            client_pid,
            granted_caps,
            heartbeat_ms,
            last_seen_ns,
            seat_ids: Vec::new(),
        }
    }

    /// Returns whether this session missed its heartbeat deadline.
    #[must_use]
    pub fn is_expired(&self, now_ns: u64) -> bool {
        let timeout_ns = u64::from(self.heartbeat_ms)
            .saturating_mul(3)
            .saturating_mul(1_000_000);
        now_ns.saturating_sub(self.last_seen_ns) > timeout_ns
    }
}
