//! Binary wire codec for envelopes, messages, and payloads.

mod payload_capture;
mod payload_events;
mod payload_input;
mod payload_input_ops;
mod payload_inspect;
mod payload_seat;
mod payload_session;
mod payload_swarm;
mod payload_workspace;
pub mod reader;
pub mod writer;

pub use reader::ByteReader;
pub use writer::ByteWriter;

use crate::constants::{HEADER_LEN, MAGIC, MAX_PAYLOAD_LEN, VER_MAJOR};
use crate::error::ProtoError;
use crate::header::MessageHeader;
use crate::messages::{
    Envelope, Message, OP_ACQUIRE_REGION_LOCK, OP_BIND_TARGET, OP_CAPTURE_FRAME, OP_CAPTURE_TARGET,
    OP_CONFIGURE_OVERLAY, OP_CREATE_SEAT, OP_CREATE_WORKSPACE, OP_DELIVERY_TIER_CHANGED,
    OP_DESTROY_SEAT, OP_DESTROY_WORKSPACE, OP_ELEMENT_TREE, OP_EMERGENCY_STOP, OP_ERROR,
    OP_FRAME_ACK, OP_GOODBYE, OP_HELLO, OP_HELLO_ACK, OP_HUMAN_ACTIVITY, OP_INSPECT_WINDOW,
    OP_LIST_WINDOWS, OP_LIST_WORKSPACES, OP_OPEN_SHM_RING, OP_PING, OP_POLICY_BLOCKED, OP_PONG,
    OP_REGION_LOCK_ACK, OP_RESUME_EMERGENCY_STOP, OP_SEAT_CREATED, OP_SEAT_RESUME, OP_SEAT_YIELD,
    OP_SHM_RING_READY, OP_SUBMIT_FRAME, OP_TARGET_BOUND, OP_TRANSFER_LEASE, OP_WINDOW_LIST,
    OP_WORKSPACE_CREATED, OP_WORKSPACE_LIST, OP_WORKSPACE_TOPOLOGY_CHANGED,
};

/// Encodes a message's payload (without header) to bytes.
pub fn encode_message(message: &Message) -> Result<Vec<u8>, ProtoError> {
    let mut w = ByteWriter::new();
    match message {
        Message::Hello(m) => payload_session::encode_hello(&mut w, m)?,
        Message::HelloAck(m) => payload_session::encode_hello_ack(&mut w, m)?,
        Message::Ping(m) => payload_session::encode_ping(&mut w, m)?,
        Message::Pong(m) => payload_session::encode_pong(&mut w, m)?,
        Message::Error(m) => payload_session::encode_error(&mut w, m)?,
        Message::Goodbye(m) => payload_session::encode_goodbye(&mut w, m)?,
        Message::ListWorkspaces => {}
        Message::WorkspaceList(m) => payload_workspace::encode_workspace_list(&mut w, m)?,
        Message::CreateWorkspace(m) => payload_workspace::encode_create_workspace(&mut w, m)?,
        Message::WorkspaceCreated(m) => payload_workspace::encode_workspace_created(&mut w, m)?,
        Message::DestroyWorkspace(m) => payload_workspace::encode_destroy_workspace(&mut w, m)?,
        Message::WorkspaceTopologyChanged(m) => {
            payload_workspace::encode_topology_changed(&mut w, m)?
        }
        Message::ListWindows(m) => payload_workspace::encode_list_windows(&mut w, m)?,
        Message::WindowList(m) => payload_workspace::encode_window_list(&mut w, m)?,
        Message::InspectWindow(m) => payload_inspect::encode_inspect_window(&mut w, m)?,
        Message::ElementTree(m) => payload_inspect::encode_element_tree(&mut w, m)?,
        Message::CaptureTarget(m) => payload_capture::encode_capture_target(&mut w, m)?,
        Message::CaptureFrame(m) => payload_capture::encode_capture_frame(&mut w, m)?,
        Message::CreateSeat(m) => payload_seat::encode_create_seat(&mut w, m)?,
        Message::SeatCreated(m) => payload_seat::encode_seat_created(&mut w, m)?,
        Message::DestroySeat(m) => payload_seat::encode_destroy_seat(&mut w, m)?,
        Message::BindTarget(m) => payload_seat::encode_bind_target(&mut w, m)?,
        Message::TargetBound(m) => payload_seat::encode_target_bound(&mut w, m)?,
        Message::ConfigureOverlay(m) => payload_seat::encode_configure_overlay(&mut w, m)?,
        Message::OpenShmRing(m) => payload_seat::encode_open_shm_ring(&mut w, m)?,
        Message::ShmRingReady(m) => payload_seat::encode_shm_ring_ready(&mut w, m)?,
        Message::TransferLease(m) => payload_swarm::encode_transfer_lease(&mut w, m)?,
        Message::AcquireRegionLock(m) => payload_swarm::encode_acquire_region_lock(&mut w, m)?,
        Message::RegionLockAck(m) => payload_swarm::encode_region_lock_ack(&mut w, m)?,
        Message::SubmitFrame(m) => payload_input::encode_submit_frame(&mut w, m)?,
        Message::FrameAck(m) => payload_input::encode_frame_ack(&mut w, m)?,
        Message::HumanActivity(m) => payload_events::encode_human_activity(&mut w, m)?,
        Message::SeatYield(m) => payload_events::encode_seat_yield(&mut w, m)?,
        Message::SeatResume(m) => payload_events::encode_seat_resume(&mut w, m)?,
        Message::DeliveryTierChanged(m) => payload_events::encode_delivery_tier_changed(&mut w, m)?,
        Message::PolicyBlocked(m) => payload_events::encode_policy_blocked(&mut w, m)?,
        Message::EmergencyStop => {}
        Message::ResumeEmergencyStop => {}
    }
    let bytes = w.into_bytes();
    if bytes.len() > MAX_PAYLOAD_LEN as usize {
        return Err(ProtoError::PayloadTooLarge {
            len: bytes.len(),
            max: MAX_PAYLOAD_LEN as usize,
        });
    }
    Ok(bytes)
}

/// Decodes a message payload for the given opcode.
///
/// Trailing bytes after a complete payload are rejected with
/// [`ProtoError::TrailingBytes`].
pub fn decode_message(msg_type: u16, payload: &[u8]) -> Result<Message, ProtoError> {
    let mut r = ByteReader::new(payload);
    let message = match msg_type {
        OP_HELLO => Message::Hello(payload_session::decode_hello(&mut r)?),
        OP_HELLO_ACK => Message::HelloAck(payload_session::decode_hello_ack(&mut r)?),
        OP_PING => Message::Ping(payload_session::decode_ping(&mut r)?),
        OP_PONG => Message::Pong(payload_session::decode_pong(&mut r)?),
        OP_ERROR => Message::Error(payload_session::decode_error(&mut r)?),
        OP_GOODBYE => Message::Goodbye(payload_session::decode_goodbye(&mut r)?),
        OP_LIST_WORKSPACES => Message::ListWorkspaces,
        OP_WORKSPACE_LIST => {
            Message::WorkspaceList(payload_workspace::decode_workspace_list(&mut r)?)
        }
        OP_CREATE_WORKSPACE => {
            Message::CreateWorkspace(payload_workspace::decode_create_workspace(&mut r)?)
        }
        OP_WORKSPACE_CREATED => {
            Message::WorkspaceCreated(payload_workspace::decode_workspace_created(&mut r)?)
        }
        OP_DESTROY_WORKSPACE => {
            Message::DestroyWorkspace(payload_workspace::decode_destroy_workspace(&mut r)?)
        }
        OP_WORKSPACE_TOPOLOGY_CHANGED => {
            Message::WorkspaceTopologyChanged(payload_workspace::decode_topology_changed(&mut r)?)
        }
        OP_LIST_WINDOWS => Message::ListWindows(payload_workspace::decode_list_windows(&mut r)?),
        OP_WINDOW_LIST => Message::WindowList(payload_workspace::decode_window_list(&mut r)?),
        OP_INSPECT_WINDOW => {
            Message::InspectWindow(payload_inspect::decode_inspect_window(&mut r)?)
        }
        OP_ELEMENT_TREE => Message::ElementTree(payload_inspect::decode_element_tree(&mut r)?),
        OP_CAPTURE_TARGET => {
            Message::CaptureTarget(payload_capture::decode_capture_target(&mut r)?)
        }
        OP_CAPTURE_FRAME => Message::CaptureFrame(payload_capture::decode_capture_frame(&mut r)?),
        OP_CREATE_SEAT => Message::CreateSeat(payload_seat::decode_create_seat(&mut r)?),
        OP_SEAT_CREATED => Message::SeatCreated(payload_seat::decode_seat_created(&mut r)?),
        OP_DESTROY_SEAT => Message::DestroySeat(payload_seat::decode_destroy_seat(&mut r)?),
        OP_BIND_TARGET => Message::BindTarget(payload_seat::decode_bind_target(&mut r)?),
        OP_TARGET_BOUND => Message::TargetBound(payload_seat::decode_target_bound(&mut r)?),
        OP_CONFIGURE_OVERLAY => {
            Message::ConfigureOverlay(payload_seat::decode_configure_overlay(&mut r)?)
        }
        OP_OPEN_SHM_RING => Message::OpenShmRing(payload_seat::decode_open_shm_ring(&mut r)?),
        OP_SHM_RING_READY => Message::ShmRingReady(payload_seat::decode_shm_ring_ready(&mut r)?),
        OP_TRANSFER_LEASE => Message::TransferLease(payload_swarm::decode_transfer_lease(&mut r)?),
        OP_ACQUIRE_REGION_LOCK => {
            Message::AcquireRegionLock(payload_swarm::decode_acquire_region_lock(&mut r)?)
        }
        OP_REGION_LOCK_ACK => {
            Message::RegionLockAck(payload_swarm::decode_region_lock_ack(&mut r)?)
        }
        OP_SUBMIT_FRAME => Message::SubmitFrame(payload_input::decode_submit_frame(&mut r)?),
        OP_FRAME_ACK => Message::FrameAck(payload_input::decode_frame_ack(&mut r)?),
        OP_HUMAN_ACTIVITY => Message::HumanActivity(payload_events::decode_human_activity(&mut r)?),
        OP_SEAT_YIELD => Message::SeatYield(payload_events::decode_seat_yield(&mut r)?),
        OP_SEAT_RESUME => Message::SeatResume(payload_events::decode_seat_resume(&mut r)?),
        OP_DELIVERY_TIER_CHANGED => {
            Message::DeliveryTierChanged(payload_events::decode_delivery_tier_changed(&mut r)?)
        }
        OP_POLICY_BLOCKED => Message::PolicyBlocked(payload_events::decode_policy_blocked(&mut r)?),
        OP_EMERGENCY_STOP => Message::EmergencyStop,
        OP_RESUME_EMERGENCY_STOP => Message::ResumeEmergencyStop,
        other => return Err(ProtoError::UnknownOpcode(other)),
    };
    r.finish()?;
    Ok(message)
}

/// Encodes a complete envelope (24-byte header + payload).
///
/// The header's `magic` and `ver_major` are validated; `msg_type` and
/// `payload_len` are normalized to match the encoded message.
pub fn encode_envelope(envelope: &Envelope) -> Result<Vec<u8>, ProtoError> {
    let payload = encode_message(&envelope.message)?;
    let payload_len = u32::try_from(payload.len()).map_err(|_| ProtoError::PayloadTooLarge {
        len: payload.len(),
        max: MAX_PAYLOAD_LEN as usize,
    })?;
    if payload_len > MAX_PAYLOAD_LEN {
        return Err(ProtoError::PayloadTooLarge {
            len: payload.len(),
            max: MAX_PAYLOAD_LEN as usize,
        });
    }

    let mut header = envelope.header;
    if header.magic != MAGIC {
        return Err(ProtoError::InvalidMagic(header.magic));
    }
    if header.ver_major != VER_MAJOR {
        return Err(ProtoError::VersionMismatch(header.ver_major));
    }
    header.msg_type = envelope.message.opcode();
    header.payload_len = payload_len;

    let mut out = Vec::with_capacity(HEADER_LEN + payload.len());
    let mut header_bytes = [0u8; HEADER_LEN];
    header.encode(&mut header_bytes);
    out.extend_from_slice(&header_bytes);
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Decodes and validates a complete envelope from `bytes`.
pub fn decode_envelope(bytes: &[u8]) -> Result<Envelope, ProtoError> {
    let header = MessageHeader::decode(bytes)?;
    let total =
        HEADER_LEN
            .checked_add(header.payload_len as usize)
            .ok_or(ProtoError::UnexpectedEof {
                needed: usize::MAX,
                remaining: bytes.len(),
            })?;
    if bytes.len() < total {
        return Err(ProtoError::UnexpectedEof {
            needed: total,
            remaining: bytes.len(),
        });
    }
    if bytes.len() > total {
        return Err(ProtoError::TrailingBytes(bytes.len() - total));
    }
    let payload = bytes
        .get(HEADER_LEN..total)
        .ok_or(ProtoError::UnexpectedEof {
            needed: total,
            remaining: bytes.len(),
        })?;
    let message = decode_message(header.msg_type, payload)?;
    Ok(Envelope { header, message })
}
