//! Message catalog (Section 6): opcodes, strongly typed payloads, and envelope.

mod events;
mod seat;
mod session;
mod workspace;

pub use events::*;
pub use seat::*;
pub use session::*;
pub use workspace::*;

use crate::header::MessageHeader;

/// Top-level protocol message with typed payloads.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// `Hello` handshake request.
    Hello(Hello),
    /// `HelloAck` handshake response.
    HelloAck(HelloAck),
    /// `Ping` heartbeat.
    Ping(Ping),
    /// `Pong` heartbeat reply.
    Pong(Pong),
    /// `Error` response.
    Error(Error),
    /// `Goodbye` disconnect notification.
    Goodbye(Goodbye),
    /// `ListWorkspaces` request (empty payload).
    ListWorkspaces,
    /// `WorkspaceList` response.
    WorkspaceList(WorkspaceList),
    /// `CreateWorkspace` request.
    CreateWorkspace(CreateWorkspace),
    /// `WorkspaceCreated` response.
    WorkspaceCreated(WorkspaceCreated),
    /// `DestroyWorkspace` request.
    DestroyWorkspace(DestroyWorkspace),
    /// `WorkspaceTopologyChanged` event.
    WorkspaceTopologyChanged(WorkspaceTopologyChanged),
    /// `ListWindows` request.
    ListWindows(ListWindows),
    /// `WindowList` response.
    WindowList(WindowList),
    /// `InspectWindow` request.
    InspectWindow(InspectWindow),
    /// `ElementTree` response.
    ElementTree(ElementTree),
    /// `CaptureTarget` request.
    CaptureTarget(CaptureTarget),
    /// `CaptureFrame` response.
    CaptureFrame(CaptureFrame),
    /// `CreateSeat` request.
    CreateSeat(CreateSeat),
    /// `SeatCreated` response.
    SeatCreated(SeatCreated),
    /// `DestroySeat` request.
    DestroySeat(DestroySeat),
    /// `BindTarget` request.
    BindTarget(BindTarget),
    /// `TargetBound` response.
    TargetBound(TargetBound),
    /// `ConfigureOverlay` request.
    ConfigureOverlay(ConfigureOverlay),
    /// `OpenShmRing` request.
    OpenShmRing(OpenShmRing),
    /// `ShmRingReady` response.
    ShmRingReady(ShmRingReady),
    /// `TransferLease` request.
    TransferLease(TransferLease),
    /// `AcquireRegionLock` request.
    AcquireRegionLock(AcquireRegionLock),
    /// `RegionLockAck` response.
    RegionLockAck(RegionLockAck),
    /// `SubmitFrame` request.
    SubmitFrame(SubmitFrame),
    /// `FrameAck` response.
    FrameAck(FrameAck),
    /// `HumanActivity` event.
    HumanActivity(HumanActivity),
    /// `SeatYield` event.
    SeatYield(SeatYield),
    /// `SeatResume` event.
    SeatResume(SeatResume),
    /// `DeliveryTierChanged` event.
    DeliveryTierChanged(DeliveryTierChanged),
    /// `PolicyBlocked` event.
    PolicyBlocked(PolicyBlocked),
    /// `EmergencyStop` event (empty payload).
    EmergencyStop,
    /// `ResumeEmergencyStop` request (empty payload).
    ResumeEmergencyStop,
}

impl Message {
    /// Returns the wire opcode for this message.
    #[must_use]
    pub const fn opcode(&self) -> u16 {
        match self {
            Self::Hello(_) => OP_HELLO,
            Self::HelloAck(_) => OP_HELLO_ACK,
            Self::Ping(_) => OP_PING,
            Self::Pong(_) => OP_PONG,
            Self::Error(_) => OP_ERROR,
            Self::Goodbye(_) => OP_GOODBYE,
            Self::ListWorkspaces => OP_LIST_WORKSPACES,
            Self::WorkspaceList(_) => OP_WORKSPACE_LIST,
            Self::CreateWorkspace(_) => OP_CREATE_WORKSPACE,
            Self::WorkspaceCreated(_) => OP_WORKSPACE_CREATED,
            Self::DestroyWorkspace(_) => OP_DESTROY_WORKSPACE,
            Self::WorkspaceTopologyChanged(_) => OP_WORKSPACE_TOPOLOGY_CHANGED,
            Self::ListWindows(_) => OP_LIST_WINDOWS,
            Self::WindowList(_) => OP_WINDOW_LIST,
            Self::InspectWindow(_) => OP_INSPECT_WINDOW,
            Self::ElementTree(_) => OP_ELEMENT_TREE,
            Self::CaptureTarget(_) => OP_CAPTURE_TARGET,
            Self::CaptureFrame(_) => OP_CAPTURE_FRAME,
            Self::CreateSeat(_) => OP_CREATE_SEAT,
            Self::SeatCreated(_) => OP_SEAT_CREATED,
            Self::DestroySeat(_) => OP_DESTROY_SEAT,
            Self::BindTarget(_) => OP_BIND_TARGET,
            Self::TargetBound(_) => OP_TARGET_BOUND,
            Self::ConfigureOverlay(_) => OP_CONFIGURE_OVERLAY,
            Self::OpenShmRing(_) => OP_OPEN_SHM_RING,
            Self::ShmRingReady(_) => OP_SHM_RING_READY,
            Self::TransferLease(_) => OP_TRANSFER_LEASE,
            Self::AcquireRegionLock(_) => OP_ACQUIRE_REGION_LOCK,
            Self::RegionLockAck(_) => OP_REGION_LOCK_ACK,
            Self::SubmitFrame(_) => OP_SUBMIT_FRAME,
            Self::FrameAck(_) => OP_FRAME_ACK,
            Self::HumanActivity(_) => OP_HUMAN_ACTIVITY,
            Self::SeatYield(_) => OP_SEAT_YIELD,
            Self::SeatResume(_) => OP_SEAT_RESUME,
            Self::DeliveryTierChanged(_) => OP_DELIVERY_TIER_CHANGED,
            Self::PolicyBlocked(_) => OP_POLICY_BLOCKED,
            Self::EmergencyStop => OP_EMERGENCY_STOP,
            Self::ResumeEmergencyStop => OP_RESUME_EMERGENCY_STOP,
        }
    }
}

/// Wire envelope: fixed header plus decoded message.
#[derive(Debug, Clone, PartialEq)]
pub struct Envelope {
    /// Envelope metadata.
    pub header: MessageHeader,
    /// Decoded message payload.
    pub message: Message,
}
