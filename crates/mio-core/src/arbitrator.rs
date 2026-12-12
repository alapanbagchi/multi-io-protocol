//! Human-first arbitration: shared-desktop yielding and emergency stop state.

use mio_proto::SHARED_DESKTOP_WORKSPACE_ID;

const NANOS_PER_MS: u64 = 1_000_000;

/// Arbitration timing and workspace configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArbitratorConfig {
    /// Human idle time after which yielded shared-desktop seats may resume.
    pub human_idle_threshold_ms: u64,
    /// Workspace identifier of the always-present shared desktop.
    pub shared_desktop_workspace_id: u32,
}

impl Default for ArbitratorConfig {
    fn default() -> Self {
        Self {
            human_idle_threshold_ms: 1500,
            shared_desktop_workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
        }
    }
}

/// Tracks human activity and emergency-stop state for seat arbitration.
#[derive(Debug, Clone)]
pub struct HumanArbitrator {
    config: ArbitratorConfig,
    last_human_input_ns: u64,
    emergency_stopped: bool,
}

impl HumanArbitrator {
    /// Creates an arbitrator from configuration.
    #[must_use]
    pub fn new(config: ArbitratorConfig) -> Self {
        Self {
            config,
            last_human_input_ns: 0,
            emergency_stopped: false,
        }
    }

    /// Returns the arbitrator configuration.
    #[must_use]
    pub const fn config(&self) -> ArbitratorConfig {
        self.config
    }

    /// Records human input activity at `now_ns`.
    pub fn record_human_activity(&mut self, now_ns: u64) {
        self.last_human_input_ns = now_ns;
    }

    /// Returns the timestamp of the most recent human input.
    #[must_use]
    pub const fn last_human_input_ns(&self) -> u64 {
        self.last_human_input_ns
    }

    /// Returns whether the human is currently within the active threshold.
    #[must_use]
    pub fn is_human_active(&self, now_ns: u64) -> bool {
        self.last_human_input_ns != 0
            && now_ns.saturating_sub(self.last_human_input_ns)
                < self
                    .config
                    .human_idle_threshold_ms
                    .saturating_mul(NANOS_PER_MS)
    }

    /// Returns whether shared-desktop seats should yield at `now_ns`.
    #[must_use]
    pub fn should_shared_desktop_yield(&self, now_ns: u64) -> bool {
        self.is_human_active(now_ns)
    }

    /// Returns whether yielded seats may resume at `now_ns`.
    #[must_use]
    pub fn can_resume(&self, now_ns: u64) -> bool {
        !self.emergency_stopped && !self.is_human_active(now_ns)
    }

    /// Returns the remaining delay in milliseconds before auto-resume.
    #[must_use]
    pub fn resume_after_ms(&self, now_ns: u64) -> u32 {
        if self.last_human_input_ns == 0 {
            return 0;
        }
        let threshold_ns = self
            .config
            .human_idle_threshold_ms
            .saturating_mul(NANOS_PER_MS);
        let elapsed = now_ns.saturating_sub(self.last_human_input_ns);
        if elapsed >= threshold_ns {
            return 0;
        }
        let remaining_ms = (threshold_ns - elapsed).div_ceil(NANOS_PER_MS);
        u32::try_from(remaining_ms).unwrap_or(u32::MAX)
    }

    /// Returns whether the global emergency stop is active.
    #[must_use]
    pub const fn is_emergency_stopped(&self) -> bool {
        self.emergency_stopped
    }

    /// Activates the global emergency stop.
    pub fn trigger_emergency_stop(&mut self) {
        self.emergency_stopped = true;
    }

    /// Clears the global emergency stop.
    pub fn reset_emergency_stop(&mut self) {
        self.emergency_stopped = false;
    }
}

impl Default for HumanArbitrator {
    fn default() -> Self {
        Self::new(ArbitratorConfig::default())
    }
}
