//! Capture target resolution for [`super::WindowsBackend`].

use mio_core::BackendError;
use mio_proto::{CaptureFrame, SHARED_DESKTOP_WORKSPACE_ID};

use crate::capture::{capture_region_png, capture_window_png};
use crate::raii::u64_to_hwnd;
use crate::windows::is_window;

use super::WindowsBackend;

impl WindowsBackend {
    pub(super) fn capture_target_impl(
        &self,
        workspace_id: u32,
        window_id: u64,
        region_id: u32,
        max_width: u32,
    ) -> Result<CaptureFrame, BackendError> {
        if workspace_id != SHARED_DESKTOP_WORKSPACE_ID
            && !self.workspaces.lock().contains(workspace_id)
        {
            return Err(BackendError::NotFound(format!("workspace {workspace_id}")));
        }
        if window_id != 0 {
            let hwnd = u64_to_hwnd(window_id)
                .filter(|hwnd| is_window(*hwnd))
                .ok_or_else(|| BackendError::NotFound(format!("window {window_id}")))?;
            return capture_window_png(hwnd, max_width);
        }
        let regions = if workspace_id == SHARED_DESKTOP_WORKSPACE_ID {
            self.regions.read().clone()
        } else {
            self.workspaces
                .lock()
                .regions(workspace_id)
                .ok_or_else(|| BackendError::NotFound(format!("workspace {workspace_id}")))?
        };
        capture_region_png(&regions, region_id, max_width)
    }
}
