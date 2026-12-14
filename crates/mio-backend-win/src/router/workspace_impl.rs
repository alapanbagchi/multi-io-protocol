//! Workspace lifecycle wiring for [`super::WindowsBackend`].

use mio_core::{BackendError, PlatformBackend};
use mio_proto::{CreateWorkspace, WorkspaceInfo, WorkspaceKind, SHARED_DESKTOP_WORKSPACE_ID};

use crate::monitors::enumerate_regions;

use super::WindowsBackend;

impl WindowsBackend {
    pub(super) fn list_workspaces_impl(&self) -> Result<Vec<WorkspaceInfo>, BackendError> {
        let live = enumerate_regions();
        let regions = if live.is_empty() {
            self.regions.read().clone()
        } else {
            *self.regions.write() = live.clone();
            live
        };
        let mut list = vec![WorkspaceInfo {
            workspace_id: SHARED_DESKTOP_WORKSPACE_ID,
            kind: WorkspaceKind::SharedDesktop,
            capabilities: self.daemon_capabilities(),
            regions,
            capture_descriptor: None,
        }];
        list.extend(self.workspaces.lock().list());
        Ok(list)
    }

    pub(super) fn create_workspace_impl(
        &self,
        req: &CreateWorkspace,
    ) -> Result<WorkspaceInfo, BackendError> {
        let capabilities = self.daemon_capabilities();
        self.workspaces.lock().create_workspace(req, capabilities)
    }

    pub(super) fn destroy_workspace_impl(&self, workspace_id: u32) -> Result<(), BackendError> {
        self.workspaces.lock().destroy_workspace(workspace_id)
    }
}
