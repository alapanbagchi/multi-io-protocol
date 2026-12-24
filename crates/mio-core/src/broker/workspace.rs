//! Broker handlers for workspace lifecycle, target capture, and shared-memory rings.

use mio_proto::{
    CaptureTarget, CreateWorkspace, DestroyWorkspace, Message, OpenShmRing, TargetKind,
    WorkspaceCreated, WorkspaceKind, DEFAULT_SHM_CAPACITY, INVALID_ID, MAX_SHM_CAPACITY,
    SHARED_DESKTOP_WORKSPACE_ID,
};

use super::{error_message, Broker, OutgoingMessage};
use crate::error::CoreError;

impl Broker {
    pub(super) fn handle_capture_target(
        &self,
        session_id: u32,
        req_seq: u32,
        req: CaptureTarget,
    ) -> Vec<OutgoingMessage> {
        if req.window_id != 0 {
            let probe = match self.backend.resolve_target(
                req.workspace_id,
                TargetKind::WindowId,
                &req.window_id.to_le_bytes(),
            ) {
                Ok(probe) => probe,
                Err(err) => {
                    return vec![error_message(
                        session_id,
                        req_seq,
                        INVALID_ID,
                        &CoreError::from(err),
                    )]
                }
            };
            if let Err(reason) = self.policy.evaluate(&probe.security) {
                let err = CoreError::PolicyBlocked(reason);
                return vec![error_message(session_id, req_seq, INVALID_ID, &err)];
            }
        }
        match self.backend.capture_target(
            req.workspace_id,
            req.window_id,
            req.region_id,
            req.max_width,
        ) {
            Ok(frame) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::CaptureFrame(frame),
            )],
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                INVALID_ID,
                &CoreError::from(err),
            )],
        }
    }

    pub(super) fn handle_open_shm_ring(
        &self,
        session_id: u32,
        req_seq: u32,
        req: OpenShmRing,
    ) -> Vec<OutgoingMessage> {
        let owned = self
            .seats
            .get(&req.seat_id)
            .is_some_and(|seat| seat.session_id == session_id);
        if !owned {
            let err = CoreError::UnknownHandle(format!("seat {}", req.seat_id));
            return vec![error_message(session_id, req_seq, req.seat_id, &err)];
        }
        let requested = if req.capacity_entries == 0 {
            DEFAULT_SHM_CAPACITY
        } else {
            req.capacity_entries.min(MAX_SHM_CAPACITY)
        };
        let capacity = requested.next_power_of_two().min(MAX_SHM_CAPACITY);
        match self.backend.open_shm_ring(req.seat_id, capacity) {
            Ok(ready) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::ShmRingReady(ready),
            )],
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                req.seat_id,
                &CoreError::from(err),
            )],
        }
    }

    pub(super) fn handle_create_workspace(
        &self,
        session_id: u32,
        req_seq: u32,
        req: CreateWorkspace,
    ) -> Vec<OutgoingMessage> {
        if req.kind == WorkspaceKind::SharedDesktop {
            let err = CoreError::InvalidPayload(
                "cannot create a second shared desktop workspace".to_owned(),
            );
            return vec![error_message(session_id, req_seq, INVALID_ID, &err)];
        }
        match self.backend.create_workspace(&req) {
            Ok(workspace) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::WorkspaceCreated(WorkspaceCreated { workspace }),
            )],
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                INVALID_ID,
                &CoreError::from(err),
            )],
        }
    }

    pub(super) fn handle_destroy_workspace(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: DestroyWorkspace,
    ) -> Vec<OutgoingMessage> {
        if req.workspace_id == SHARED_DESKTOP_WORKSPACE_ID {
            let err =
                CoreError::InvalidPayload("cannot destroy shared desktop workspace".to_owned());
            return vec![error_message(session_id, req_seq, INVALID_ID, &err)];
        }
        let hosted_seats: Vec<u32> = self
            .seats
            .values()
            .filter(|seat| seat.workspace_id == req.workspace_id)
            .map(|seat| seat.seat_id)
            .collect();
        for seat_id in hosted_seats {
            self.teardown_seat(seat_id);
        }
        match self.backend.destroy_workspace(req.workspace_id) {
            Ok(()) => Vec::new(),
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                INVALID_ID,
                &CoreError::from(err),
            )],
        }
    }
}
