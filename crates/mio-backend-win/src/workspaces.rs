//! Dynamic isolated workspace lifecycle tracking for the Windows backend.

use std::collections::BTreeMap;

use mio_core::BackendError;
use mio_proto::{
    CreateWorkspace, Region, WorkspaceInfo, WorkspaceKind, REGION_FLAG_CAPTURE_AVAILABLE,
    REGION_FLAG_PRIMARY, REGION_FLAG_VIRTUAL, SHARED_DESKTOP_WORKSPACE_ID,
};

use crate::monitors::enumerate_regions;

const DEFAULT_REFRESH_MHZ: u32 = 60_000;

/// Tracks dynamic `IsolatedVisual` and `IsolatedSession` workspaces (`id >= 2`).
#[derive(Debug)]
pub(crate) struct WorkspaceManager {
    next_id: u32,
    workspaces: BTreeMap<u32, WorkspaceInfo>,
}

impl WorkspaceManager {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 2,
            workspaces: BTreeMap::new(),
        }
    }

    pub(crate) fn create_workspace(
        &mut self,
        req: &CreateWorkspace,
        capabilities: u64,
    ) -> Result<WorkspaceInfo, BackendError> {
        match req.kind {
            WorkspaceKind::SharedDesktop => Err(BackendError::Unsupported(
                "cannot dynamically create the shared desktop workspace".to_owned(),
            )),
            WorkspaceKind::IsolatedVisual => self.create_isolated_visual(capabilities),
            WorkspaceKind::IsolatedSession => self.create_isolated_session(req, capabilities),
        }
    }

    pub(crate) fn destroy_workspace(&mut self, workspace_id: u32) -> Result<(), BackendError> {
        if workspace_id == SHARED_DESKTOP_WORKSPACE_ID {
            return Err(BackendError::Unsupported(
                "cannot destroy the shared desktop workspace".to_owned(),
            ));
        }
        self.workspaces
            .remove(&workspace_id)
            .map(|_| ())
            .ok_or_else(|| BackendError::NotFound(format!("workspace {workspace_id}")))
    }

    pub(crate) fn list(&self) -> Vec<WorkspaceInfo> {
        self.workspaces.values().cloned().collect()
    }

    pub(crate) fn contains(&self, workspace_id: u32) -> bool {
        self.workspaces.contains_key(&workspace_id)
    }

    pub(crate) fn regions(&self, workspace_id: u32) -> Option<Vec<Region>> {
        self.workspaces
            .get(&workspace_id)
            .map(|workspace| workspace.regions.clone())
    }

    fn create_isolated_visual(&mut self, capabilities: u64) -> Result<WorkspaceInfo, BackendError> {
        let live = enumerate_regions();
        let region = live
            .into_iter()
            .find(|region| {
                (region.flags & REGION_FLAG_PRIMARY) == 0
                    || (region.flags & REGION_FLAG_VIRTUAL) != 0
            })
            .ok_or_else(|| {
                BackendError::Unsupported(
                    "no secondary or WHQL IddCx virtual display found for IsolatedVisual"
                        .to_owned(),
                )
            })?;
        let workspace_id = self.allocate_id();
        let workspace = WorkspaceInfo {
            workspace_id,
            kind: WorkspaceKind::IsolatedVisual,
            capabilities,
            regions: vec![region],
            capture_descriptor: Some(format!("mio-isolated-visual:{workspace_id}")),
        };
        self.workspaces.insert(workspace_id, workspace.clone());
        Ok(workspace)
    }

    fn create_isolated_session(
        &mut self,
        req: &CreateWorkspace,
        capabilities: u64,
    ) -> Result<WorkspaceInfo, BackendError> {
        if req.width == 0 || req.height == 0 {
            return Err(BackendError::Unsupported(
                "IsolatedSession workspace dimensions must be non-zero".to_owned(),
            ));
        }
        let workspace_id = self.allocate_id();
        let region = Region {
            region_id: 1,
            x: 0,
            y: 0,
            width: req.width,
            height: req.height,
            scale_x_fp16: req.scale_fp16,
            scale_y_fp16: req.scale_fp16,
            refresh_mhz: DEFAULT_REFRESH_MHZ,
            flags: REGION_FLAG_PRIMARY | REGION_FLAG_VIRTUAL | REGION_FLAG_CAPTURE_AVAILABLE,
            name: if req.label.is_empty() {
                format!("isolated-session-{workspace_id}")
            } else {
                req.label.clone()
            },
        };
        let workspace = WorkspaceInfo {
            workspace_id,
            kind: WorkspaceKind::IsolatedSession,
            capabilities,
            regions: vec![region],
            capture_descriptor: Some(format!("mio-isolated-session:{workspace_id}")),
        };
        self.workspaces.insert(workspace_id, workspace.clone());
        Ok(workspace)
    }

    fn allocate_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }
}

impl Default for WorkspaceManager {
    fn default() -> Self {
        Self::new()
    }
}
