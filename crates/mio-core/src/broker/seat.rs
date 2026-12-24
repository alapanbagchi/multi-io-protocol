//! Broker handlers for seat creation, teardown, and overlay configuration.

use mio_proto::{
    CreateSeat, DeliveryTier, KeymapFormat, Message, SeatCreated, WorkspaceKind, INVALID_ID,
    SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK, SEAT_FLAG_REQUIRE_CONCURRENT_FOCUS,
};

use super::helpers::next_id;
use super::{error_message, Broker, OutgoingMessage};
use crate::error::CoreError;
use crate::rate_limit::SeatRateLimiter;
use crate::seat::{SeatInit, SeatLifecycle, SeatState};

mod bind;

impl Broker {
    pub(super) fn handle_create_seat(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: CreateSeat,
        now_ns: u64,
    ) -> Vec<OutgoingMessage> {
        if req.flags & SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK != 0
            && req.flags & SEAT_FLAG_REQUIRE_CONCURRENT_FOCUS != 0
        {
            let err = CoreError::InvalidPayload(
                "conflicting serialized-fallback and concurrent-focus seat flags".to_owned(),
            );
            return vec![error_message(session_id, req_seq, INVALID_ID, &err)];
        }
        let workspaces = match self.backend.list_workspaces() {
            Ok(workspaces) => workspaces,
            Err(err) => {
                return vec![error_message(
                    session_id,
                    req_seq,
                    INVALID_ID,
                    &CoreError::from(err),
                )]
            }
        };
        let Some(workspace) = workspaces
            .into_iter()
            .find(|w| w.workspace_id == req.workspace_id)
        else {
            let err = CoreError::UnknownHandle(format!("workspace {}", req.workspace_id));
            return vec![error_message(session_id, req_seq, INVALID_ID, &err)];
        };

        let session_caps = self
            .sessions
            .get(&session_id)
            .map_or(0, |session| session.granted_caps);
        let granted_caps = req.requested_caps & session_caps;
        let default_tier = if workspace.kind == WorkspaceKind::IsolatedSession {
            DeliveryTier::NativeMultiSeat
        } else {
            DeliveryTier::SyntheticPointer
        };
        let seat_id = next_id(&mut self.next_seat_id);
        let rate_limiter = SeatRateLimiter::new(self.config.rate_limit, now_ns);
        let mut seat = SeatState::new(SeatInit {
            seat_id,
            session_id,
            workspace_id: req.workspace_id,
            label: req.label,
            granted_caps,
            flags: req.flags,
            overlay: req.overlay.clone(),
            default_tier,
            rate_limiter,
        });
        let initially_yielded = self.arbitrator.is_emergency_stopped()
            || (req.workspace_id == self.arbitrator.config().shared_desktop_workspace_id
                && self.arbitrator.should_shared_desktop_yield(now_ns));
        if initially_yielded {
            seat.lifecycle = SeatLifecycle::Yielded;
        }
        self.overlay.upsert_seat(seat_id, &req.overlay);
        self.overlay
            .update_status(seat_id, initially_yielded, false);
        self.seats.insert(seat_id, seat);
        if let Some(session) = self.sessions.get_mut(&session_id) {
            session.seat_ids.push(seat_id);
        }

        let created = SeatCreated {
            seat_id,
            granted_caps,
            default_tier,
            keymap_format: KeymapFormat::HidUsagePage07,
            keymap_fd_or_bytes: Vec::new(),
        };
        vec![OutgoingMessage::response(
            session_id,
            req_seq,
            Message::SeatCreated(created),
        )]
    }

    pub(super) fn handle_destroy_seat(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: mio_proto::DestroySeat,
    ) -> Vec<OutgoingMessage> {
        let owned = self
            .seats
            .get(&req.seat_id)
            .is_some_and(|seat| seat.session_id == session_id);
        if !owned {
            let err = CoreError::UnknownHandle(format!("seat {}", req.seat_id));
            return vec![error_message(session_id, req_seq, req.seat_id, &err)];
        }
        self.teardown_seat(req.seat_id);
        Vec::new()
    }

    pub(super) fn handle_configure_overlay(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: mio_proto::ConfigureOverlay,
    ) -> Vec<OutgoingMessage> {
        let owned = self
            .seats
            .get(&req.seat_id)
            .is_some_and(|seat| seat.session_id == session_id);
        if !owned {
            let err = CoreError::UnknownHandle(format!("seat {}", req.seat_id));
            return vec![error_message(session_id, req_seq, req.seat_id, &err)];
        }
        if let Some(seat) = self.seats.get_mut(&req.seat_id) {
            seat.overlay = req.overlay.clone();
        }
        self.overlay.upsert_seat(req.seat_id, &req.overlay);
        Vec::new()
    }

    pub(super) fn teardown_seat(&mut self, seat_id: u32) {
        let owner = self.seats.get(&seat_id).map(|seat| seat.session_id);
        self.execute_dead_man_release(seat_id);
        self.leases.release_seat(seat_id);
        self.region_locks.release_seat(seat_id);
        self.overlay.remove_seat(seat_id);
        self.seats.remove(&seat_id);
        self.blocked_reasons.remove(&seat_id);
        if let Some(owner) = owner {
            if let Some(session) = self.sessions.get_mut(&owner) {
                session.seat_ids.retain(|id| *id != seat_id);
            }
        }
        self.backend.on_seat_destroyed(seat_id);
    }
}
