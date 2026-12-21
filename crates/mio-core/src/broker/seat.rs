use mio_proto::{
    CreateSeat, DeliveryTier, KeymapFormat, LeaseMode, Message, PolicyBlocked, SeatCreated,
    TargetBound, WorkspaceKind, INVALID_ID,
};

use super::helpers::next_id;
use super::{error_message, Broker, OutgoingMessage};
use crate::error::CoreError;
use crate::rate_limit::SeatRateLimiter;
use crate::seat::{SeatLifecycle, SeatState};

impl Broker {
    pub(super) fn handle_create_seat(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: CreateSeat,
        now_ns: u64,
    ) -> Vec<OutgoingMessage> {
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
        let seat = SeatState::new(
            seat_id,
            session_id,
            req.workspace_id,
            req.label,
            granted_caps,
            req.flags,
            req.overlay.clone(),
            default_tier,
            rate_limiter,
        );
        self.overlay.upsert_seat(seat_id, &req.overlay);
        self.overlay.update_status(seat_id, false, false);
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

    pub(super) fn handle_bind_target(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: mio_proto::BindTarget,
    ) -> Vec<OutgoingMessage> {
        let Some(workspace_id) = self
            .seats
            .get(&req.seat_id)
            .filter(|seat| seat.session_id == session_id)
            .map(|seat| seat.workspace_id)
        else {
            let err = CoreError::UnknownHandle(format!("seat {}", req.seat_id));
            return vec![error_message(session_id, req_seq, req.seat_id, &err)];
        };
        let probe =
            match self
                .backend
                .resolve_target(workspace_id, req.target_kind, &req.target_ref)
            {
                Ok(probe) => probe,
                Err(err) => {
                    return vec![error_message(
                        session_id,
                        req_seq,
                        req.seat_id,
                        &CoreError::from(err),
                    )]
                }
            };

        if let Err(reason) = self.policy.evaluate(&probe.security) {
            let window_id = probe.target.window_id.unwrap_or(0);
            self.mark_policy_blocked(req.seat_id, reason, Some(probe.target), window_id);
            let err = CoreError::PolicyBlocked(reason);
            return vec![
                OutgoingMessage::event(
                    session_id,
                    Message::PolicyBlocked(PolicyBlocked {
                        seat_id: req.seat_id,
                        window_id,
                        policy_reason: reason,
                    }),
                ),
                error_message(session_id, req_seq, req.seat_id, &err),
            ];
        }

        let mut out = Vec::new();
        let mut lease_id = INVALID_ID;
        if req.lease_mode != LeaseMode::None {
            if let Some(window_id) = probe.target.window_id {
                let result = match self.leases.acquire(req.seat_id, window_id, req.lease_mode) {
                    Ok(result) => result,
                    Err(conflict) => {
                        let err = CoreError::LeaseContested(conflict.holder());
                        return vec![error_message(session_id, req_seq, req.seat_id, &err)];
                    }
                };
                lease_id = result.lease_id;
                self.handle_preemption(&result, &mut out);
            }
        }

        let Some(seat) = self.seats.get_mut(&req.seat_id) else {
            return out;
        };
        let granted_caps = seat.granted_caps & probe.capabilities;
        seat.bound_target = Some(probe.target);
        seat.resolved_tier = probe.suggested_tier;
        seat.lease_id = lease_id;
        seat.lifecycle = SeatLifecycle::Active;
        seat.granted_caps = granted_caps;
        self.blocked_reasons.remove(&req.seat_id);
        self.overlay.update_status(req.seat_id, false, false);

        out.push(OutgoingMessage::response(
            session_id,
            req_seq,
            Message::TargetBound(TargetBound {
                seat_id: req.seat_id,
                resolved_tier: probe.suggested_tier,
                granted_caps,
                lease_id,
            }),
        ));
        out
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
