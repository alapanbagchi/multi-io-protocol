//! High-level RPC operations for [`MioClient`].

use mio_proto::{
    AcquireRegionLock, BindTarget, CaptureFrame, CaptureTarget, ConfigureOverlay, CreateSeat,
    CreateWorkspace, DestroySeat, DestroyWorkspace, ElementTree, FrameAck, Goodbye, InputFrame,
    InspectWindow, ListWindows, Message, OpenShmRing, OverlayConfig, Ping, Pong, Rect,
    RegionLockAck, SeatCreated, ShmRingReady, SubmitFrame, TargetBound, TransferLease, WindowInfo,
    WorkspaceInfo,
};

use super::MioClient;
use crate::error::ClientError;
use crate::framing::FrameStream;

impl<S: FrameStream> MioClient<S> {
    /// Sends a heartbeat request and returns the daemon's `Pong`.
    pub fn ping(&mut self, nonce: u64) -> Result<Pong, ClientError> {
        self.request_expect(Message::Ping(Ping { nonce }), "Pong", |msg| match msg {
            Message::Pong(pong) if pong.nonce == nonce => Some(pong),
            _ => None,
        })
    }

    /// Lists all workspaces visible to the session.
    pub fn list_workspaces(&mut self) -> Result<Vec<WorkspaceInfo>, ClientError> {
        self.request_expect(Message::ListWorkspaces, "WorkspaceList", |msg| match msg {
            Message::WorkspaceList(list) => Some(list.workspaces),
            _ => None,
        })
    }

    /// Lists windows visible in the given workspace.
    pub fn list_windows(&mut self, workspace_id: u32) -> Result<Vec<WindowInfo>, ClientError> {
        self.request_expect(
            Message::ListWindows(ListWindows { workspace_id }),
            "WindowList",
            |msg| match msg {
                Message::WindowList(list) => Some(list.windows),
                _ => None,
            },
        )
    }

    /// Inspects semantic UI elements inside a target window.
    pub fn inspect_window(
        &mut self,
        workspace_id: u32,
        window_id: u64,
        max_depth: u8,
        max_elements: u16,
    ) -> Result<ElementTree, ClientError> {
        self.request_expect(
            Message::InspectWindow(InspectWindow {
                workspace_id,
                window_id,
                max_depth,
                max_elements,
            }),
            "ElementTree",
            |msg| match msg {
                Message::ElementTree(tree) => Some(tree),
                _ => None,
            },
        )
    }

    /// Creates a virtual input seat.
    pub fn create_seat(&mut self, req: CreateSeat) -> Result<SeatCreated, ClientError> {
        self.request_expect(Message::CreateSeat(req), "SeatCreated", |msg| match msg {
            Message::SeatCreated(created) => Some(created),
            _ => None,
        })
    }

    /// Destroys a virtual input seat (fire-and-forget; no response opcode exists).
    pub fn destroy_seat(&mut self, seat_id: u32) -> Result<(), ClientError> {
        self.send_oneway(Message::DestroySeat(DestroySeat { seat_id }))
    }

    /// Binds a seat to a target window, process, or CDP endpoint.
    pub fn bind_target(&mut self, req: BindTarget) -> Result<TargetBound, ClientError> {
        self.request_expect(Message::BindTarget(req), "TargetBound", |msg| match msg {
            Message::TargetBound(bound) => Some(bound),
            _ => None,
        })
    }

    /// Updates a seat's overlay configuration (fire-and-forget).
    pub fn configure_overlay(
        &mut self,
        seat_id: u32,
        overlay: OverlayConfig,
    ) -> Result<(), ClientError> {
        self.send_oneway(Message::ConfigureOverlay(ConfigureOverlay {
            seat_id,
            overlay,
        }))
    }

    /// Transfers an exclusive window lease between seats.
    pub fn transfer_lease(
        &mut self,
        from_seat_id: u32,
        to_seat_id: u32,
        window_id: u64,
    ) -> Result<TargetBound, ClientError> {
        self.request_expect(
            Message::TransferLease(TransferLease {
                from_seat_id,
                to_seat_id,
                window_id,
            }),
            "TargetBound",
            |msg| match msg {
                Message::TargetBound(bound) => Some(bound),
                _ => None,
            },
        )
    }

    /// Acquires or releases a sub-rectangle region lock for a seat.
    pub fn acquire_region_lock(
        &mut self,
        seat_id: u32,
        window_id: u64,
        rect: Rect,
    ) -> Result<RegionLockAck, ClientError> {
        self.request_expect(
            Message::AcquireRegionLock(AcquireRegionLock {
                seat_id,
                window_id,
                rect,
            }),
            "RegionLockAck",
            |msg| match msg {
                Message::RegionLockAck(ack) => Some(ack),
                _ => None,
            },
        )
    }

    /// Submits one atomic input frame and waits for its acknowledgement.
    pub fn submit_frame(&mut self, frame: InputFrame) -> Result<FrameAck, ClientError> {
        self.request_expect(
            Message::SubmitFrame(SubmitFrame { frame }),
            "FrameAck",
            |msg| match msg {
                Message::FrameAck(ack) => Some(ack),
                _ => None,
            },
        )
    }

    /// Captures a window or region as an encoded image frame.
    pub fn capture_target(
        &mut self,
        workspace_id: u32,
        window_id: u64,
        region_id: u32,
        max_width: u32,
    ) -> Result<CaptureFrame, ClientError> {
        self.request_expect(
            Message::CaptureTarget(CaptureTarget {
                workspace_id,
                window_id,
                region_id,
                max_width,
            }),
            "CaptureFrame",
            |msg| match msg {
                Message::CaptureFrame(frame) => Some(frame),
                _ => None,
            },
        )
    }

    /// Clears an active emergency stop (fire-and-forget).
    pub fn resume_emergency_stop(&mut self) -> Result<(), ClientError> {
        self.send_oneway(Message::ResumeEmergencyStop)
    }

    /// Establishes a shared-memory input ring for a seat.
    pub fn open_shm_ring(
        &mut self,
        seat_id: u32,
        capacity_entries: u32,
    ) -> Result<ShmRingReady, ClientError> {
        self.request_expect(
            Message::OpenShmRing(OpenShmRing {
                seat_id,
                capacity_entries,
            }),
            "ShmRingReady",
            |msg| match msg {
                Message::ShmRingReady(ready) => Some(ready),
                _ => None,
            },
        )
    }

    /// Creates a workspace and returns its descriptor.
    pub fn create_workspace(&mut self, req: CreateWorkspace) -> Result<WorkspaceInfo, ClientError> {
        self.request_expect(
            Message::CreateWorkspace(req),
            "WorkspaceCreated",
            |msg| match msg {
                Message::WorkspaceCreated(created) => Some(created.workspace),
                _ => None,
            },
        )
    }

    /// Destroys a workspace (fire-and-forget).
    pub fn destroy_workspace(&mut self, workspace_id: u32) -> Result<(), ClientError> {
        self.send_oneway(Message::DestroyWorkspace(DestroyWorkspace { workspace_id }))
    }

    /// Sends a graceful disconnect notification (fire-and-forget).
    pub fn goodbye(&mut self, reason: u16) -> Result<(), ClientError> {
        self.send_oneway(Message::Goodbye(Goodbye { reason }))
    }
}
