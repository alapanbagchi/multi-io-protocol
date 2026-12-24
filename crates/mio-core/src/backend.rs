//! Platform backend abstraction and overlay sink interfaces.

use mio_proto::{
    CaptureFrame, CreateWorkspace, DeliveryTier, InputOp, OsKind, ShmRingReady, TargetKind,
    WindowInfo, WorkspaceInfo,
};

use crate::error::BackendError;

mod overlay;
pub use overlay::{NoopOverlaySink, OverlayAnnotation, OverlaySink};

/// A target resolved by a platform backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundTarget {
    /// Kind of target reference that produced this binding.
    pub kind: TargetKind,
    /// OS window identifier, if applicable.
    pub window_id: Option<u64>,
    /// Owning process identifier, if applicable.
    pub pid: Option<u32>,
    /// Chrome DevTools Protocol endpoint URL, if applicable.
    pub cdp_url: Option<String>,
}

impl BoundTarget {
    /// Returns a workspace-wide unbound target descriptor.
    #[must_use]
    pub fn workspace_wide() -> Self {
        Self {
            kind: TargetKind::None,
            window_id: None,
            pid: None,
            cdp_url: None,
        }
    }
}

/// Security-relevant metadata about a resolved target.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TargetSecurityInfo {
    /// Target runs as a protected process (anti-cheat, DRM, etc.).
    pub is_protected_process: bool,
    /// Target has a higher integrity level than the daemon (UIPI).
    pub is_elevated_uipi: bool,
    /// Target is a fullscreen-exclusive surface.
    pub is_fullscreen_exclusive: bool,
    /// Process executable name.
    pub process_name: String,
    /// Top-level window title.
    pub window_title: String,
    /// Application identifier.
    pub app_id: String,
}

/// Result of resolving or probing a target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetProbe {
    /// Resolved target descriptor.
    pub target: BoundTarget,
    /// Security metadata used by the policy guard.
    pub security: TargetSecurityInfo,
    /// Highest-concurrency delivery tier suggested by the backend.
    pub suggested_tier: DeliveryTier,
    /// Capability bitmask granted for this target.
    pub capabilities: u64,
}

/// Context passed to the backend for one atomic input frame.
#[derive(Debug)]
pub struct DispatchContext<'a> {
    /// Owning session handle.
    pub session_id: u32,
    /// Seat handle.
    pub seat_id: u32,
    /// Workspace handle.
    pub workspace_id: u32,
    /// Whether the seat allows cooperative serialized fallback (tier 4).
    pub allow_serialized_fallback: bool,
    /// Target bound to the seat, or a workspace-wide descriptor.
    pub bound_target: &'a BoundTarget,
    /// Delivery tier resolved for this dispatch.
    pub resolved_tier: DeliveryTier,
    /// Current pointer region.
    pub cursor_region_id: u32,
    /// Current logical pointer X.
    pub cursor_x: f32,
    /// Current logical pointer Y.
    pub cursor_y: f32,
}

/// Result of dispatching an input frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DispatchOutcome {
    /// Delivery tier actually used.
    pub applied_tier: DeliveryTier,
    /// Updated pointer region.
    pub new_cursor_region_id: u32,
    /// Updated logical pointer X.
    pub new_cursor_x: f32,
    /// Updated logical pointer Y.
    pub new_cursor_y: f32,
    /// Dispatch latency in microseconds.
    pub dispatch_latency_us: u32,
}

/// OS-specific backend implementing workspace discovery, target probing, and
/// tiered input dispatch.
pub trait PlatformBackend: Send + Sync {
    /// Returns the host operating system kind.
    fn os_kind(&self) -> OsKind;
    /// Returns the daemon-wide capability bitmask supported by this backend.
    fn daemon_capabilities(&self) -> u64;
    /// Lists workspaces and their regions.
    fn list_workspaces(&self) -> Result<Vec<WorkspaceInfo>, BackendError>;
    /// Lists top-level windows in a workspace.
    fn list_windows(&self, workspace_id: u32) -> Result<Vec<WindowInfo>, BackendError>;
    /// Resolves a target reference into a probe with security metadata.
    fn resolve_target(
        &self,
        workspace_id: u32,
        kind: TargetKind,
        target_ref: &[u8],
    ) -> Result<TargetProbe, BackendError>;
    /// Probes the target at a logical coordinate, if any.
    fn probe_point(&self, workspace_id: u32, region_id: u32, x: f32, y: f32)
        -> Option<TargetProbe>;
    /// Atomically dispatches one frame of input operations.
    fn dispatch_frame(
        &self,
        ctx: &DispatchContext<'_>,
        ops: &[InputOp],
    ) -> Result<DispatchOutcome, BackendError>;
    /// Synchronously releases held inputs on a seat.
    fn release_inputs(
        &self,
        seat_id: u32,
        workspace_id: u32,
        target: &BoundTarget,
        release_ops: &[InputOp],
    ) -> Result<(), BackendError>;
    /// Notifies the backend that a seat has been destroyed so per-seat OS
    /// handles (such as synthetic pointer devices) can be released cleanly.
    fn on_seat_destroyed(&self, _seat_id: u32) {}
    /// Inspects semantic UI elements inside a target window.
    fn inspect_window(
        &self,
        _workspace_id: u32,
        _window_id: u64,
        _max_depth: u8,
        _max_elements: u16,
    ) -> Result<Vec<mio_proto::UiElementInfo>, BackendError> {
        Err(BackendError::Unsupported(
            "window inspection unsupported".to_owned(),
        ))
    }
    /// Refreshes and returns updated display regions for `workspace_id` after a
    /// hot-plug or DPI change.
    fn refresh_regions(&self, _workspace_id: u32) -> Option<Vec<mio_proto::Region>> {
        None
    }
    /// Captures a target window or region into an encoded frame.
    fn capture_target(
        &self,
        _workspace_id: u32,
        _window_id: u64,
        _region_id: u32,
        _max_width: u32,
    ) -> Result<CaptureFrame, BackendError> {
        Err(BackendError::Unsupported(
            "target capture unsupported".to_owned(),
        ))
    }
    /// Opens a shared-memory input ring for the given seat.
    fn open_shm_ring(
        &self,
        _seat_id: u32,
        _capacity_entries: u32,
    ) -> Result<ShmRingReady, BackendError> {
        Err(BackendError::Unsupported(
            "shared-memory ring unsupported".to_owned(),
        ))
    }
    /// Creates an isolated workspace.
    fn create_workspace(&self, _req: &CreateWorkspace) -> Result<WorkspaceInfo, BackendError> {
        Err(BackendError::Unsupported(
            "workspace creation unsupported".to_owned(),
        ))
    }
    /// Destroys an isolated workspace.
    fn destroy_workspace(&self, _workspace_id: u32) -> Result<(), BackendError> {
        Err(BackendError::Unsupported(
            "workspace destruction unsupported".to_owned(),
        ))
    }
}
