//! Tiered Windows backend router implementing `mio_core::PlatformBackend`.

#![cfg(windows)]

mod capture_impl;
mod dispatch;
mod dispatch_ops;
mod release;
mod resolve;
mod shm_impl;
mod workspace_impl;

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

use mio_core::{
    BackendError, BoundTarget, DispatchContext, DispatchOutcome, PlatformBackend, TargetProbe,
};
use mio_proto::{
    CaptureFrame, CreateWorkspace, InputOp, OsKind, Region, ShmRingReady, TargetKind,
    UiElementInfo, WindowInfo, WorkspaceInfo, CAP_CAPTURE_EXCLUDE, CAP_KEYBOARD_RAW,
    CAP_MULTI_TOUCH, CAP_OVERLAY, CAP_POINTER_ABS, CAP_POINTER_REL, CAP_SEMANTIC_UI,
    CAP_TEXT_COMMIT, SHARED_DESKTOP_WORKSPACE_ID,
};
use parking_lot::{Mutex, RwLock};

use crate::monitors::{enumerate_regions, region_to_physical};
use crate::shm_ring::ShmRingManager;
use crate::tier_cdp::CdpRouter;
use crate::tier_serialized::SerializedFallback;
use crate::tier_synthetic::SyntheticPointerManager;
use crate::tier_uia::UiaWorker;
use crate::windows::{enumerate_windows, window_from_physical_point};
use crate::workspaces::WorkspaceManager;

/// Configuration for [`WindowsBackend`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowsBackendConfig {
    /// Milliseconds of human idle time required before Tier 4 fallback runs.
    pub human_idle_threshold_ms: u64,
    /// UIA transaction timeout in milliseconds (defaults to 500 ms).
    pub uia_timeout_ms: u32,
    /// Whether DWM capture exclusion (`WDA_EXCLUDEFROMCAPTURE`) is available.
    pub capture_exclude_supported: bool,
}

impl Default for WindowsBackendConfig {
    fn default() -> Self {
        Self {
            human_idle_threshold_ms: 500,
            uia_timeout_ms: 500,
            capture_exclude_supported: true,
        }
    }
}

/// Windows 10/11 zero-invasion tiered delivery backend.
#[derive(Debug)]
pub struct WindowsBackend {
    config: WindowsBackendConfig,
    last_human_input_ns: Arc<AtomicU64>,
    uia: UiaWorker,
    synthetic: SyntheticPointerManager,
    serialized: SerializedFallback,
    cdp: CdpRouter,
    regions: RwLock<Vec<Region>>,
    last_cursor: Mutex<HashMap<u32, (u32, f32, f32)>>,
    shm: ShmRingManager,
    workspaces: Mutex<WorkspaceManager>,
}

impl WindowsBackend {
    /// Creates the backend and initializes its UIA and CDP worker threads.
    pub fn new(config: WindowsBackendConfig) -> Result<Self, BackendError> {
        let last_human_input_ns = Arc::new(AtomicU64::new(0));
        let uia = UiaWorker::new(config.uia_timeout_ms)?;
        let cdp = CdpRouter::new()?;
        let serialized = SerializedFallback::new(
            Arc::clone(&last_human_input_ns),
            config.human_idle_threshold_ms,
        );
        let regions = enumerate_regions();
        Ok(Self {
            config,
            last_human_input_ns,
            uia,
            synthetic: SyntheticPointerManager::new(),
            serialized,
            cdp,
            regions: RwLock::new(regions),
            last_cursor: Mutex::new(HashMap::new()),
            shm: ShmRingManager::default(),
            workspaces: Mutex::new(WorkspaceManager::new()),
        })
    }

    /// Shares the atomic timestamp updated by the passive human watcher.
    #[must_use]
    pub fn last_human_input_ns(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.last_human_input_ns)
    }
}

impl PlatformBackend for WindowsBackend {
    fn os_kind(&self) -> OsKind {
        OsKind::Windows
    }

    fn daemon_capabilities(&self) -> u64 {
        let mut caps = CAP_POINTER_ABS
            | CAP_POINTER_REL
            | CAP_MULTI_TOUCH
            | CAP_KEYBOARD_RAW
            | CAP_TEXT_COMMIT
            | CAP_SEMANTIC_UI
            | CAP_OVERLAY;
        if self.config.capture_exclude_supported {
            caps |= CAP_CAPTURE_EXCLUDE;
        }
        caps
    }

    fn list_workspaces(&self) -> Result<Vec<WorkspaceInfo>, BackendError> {
        self.list_workspaces_impl()
    }

    fn list_windows(&self, workspace_id: u32) -> Result<Vec<WindowInfo>, BackendError> {
        if workspace_id != SHARED_DESKTOP_WORKSPACE_ID {
            return Err(BackendError::NotFound(format!("workspace {workspace_id}")));
        }
        Ok(enumerate_windows())
    }

    fn resolve_target(
        &self,
        workspace_id: u32,
        kind: TargetKind,
        target_ref: &[u8],
    ) -> Result<TargetProbe, BackendError> {
        self.resolve_target_impl(workspace_id, kind, target_ref)
    }

    fn probe_point(
        &self,
        workspace_id: u32,
        region_id: u32,
        x: f32,
        y: f32,
    ) -> Option<TargetProbe> {
        if workspace_id != SHARED_DESKTOP_WORKSPACE_ID {
            return None;
        }
        let regions = self.regions.read().clone();
        let (px, py) = region_to_physical(&regions, region_id, x, y)?;
        let hwnd = window_from_physical_point(px, py)?;
        Some(self.probe_hwnd(hwnd))
    }

    fn dispatch_frame(
        &self,
        ctx: &DispatchContext<'_>,
        ops: &[InputOp],
    ) -> Result<DispatchOutcome, BackendError> {
        self.dispatch_frame_impl(ctx, ops)
    }

    fn release_inputs(
        &self,
        seat_id: u32,
        _workspace_id: u32,
        target: &BoundTarget,
        release_ops: &[InputOp],
    ) -> Result<(), BackendError> {
        self.release_inputs_impl(seat_id, target, release_ops)
    }

    fn on_seat_destroyed(&self, seat_id: u32) {
        self.synthetic.remove_seat(seat_id);
        self.last_cursor.lock().remove(&seat_id);
        self.shm.remove_seat(seat_id);
    }

    fn inspect_window(
        &self,
        workspace_id: u32,
        window_id: u64,
        max_depth: u8,
        max_elements: u16,
    ) -> Result<Vec<UiElementInfo>, BackendError> {
        if workspace_id != SHARED_DESKTOP_WORKSPACE_ID {
            return Err(BackendError::NotFound(format!("workspace {workspace_id}")));
        }
        self.uia.inspect_window(window_id, max_depth, max_elements)
    }

    fn refresh_regions(&self, workspace_id: u32) -> Option<Vec<Region>> {
        if workspace_id != SHARED_DESKTOP_WORKSPACE_ID {
            return None;
        }
        let regions = enumerate_regions();
        *self.regions.write() = regions.clone();
        Some(regions)
    }

    fn capture_target(
        &self,
        workspace_id: u32,
        window_id: u64,
        region_id: u32,
        max_width: u32,
    ) -> Result<CaptureFrame, BackendError> {
        self.capture_target_impl(workspace_id, window_id, region_id, max_width)
    }

    fn open_shm_ring(
        &self,
        seat_id: u32,
        capacity_entries: u32,
    ) -> Result<ShmRingReady, BackendError> {
        self.open_shm_ring_impl(seat_id, capacity_entries)
    }

    fn create_workspace(&self, req: &CreateWorkspace) -> Result<WorkspaceInfo, BackendError> {
        self.create_workspace_impl(req)
    }

    fn destroy_workspace(&self, workspace_id: u32) -> Result<(), BackendError> {
        self.destroy_workspace_impl(workspace_id)
    }
}
