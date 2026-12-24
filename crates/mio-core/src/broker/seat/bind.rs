//! Broker handler for binding seats to resolved targets and window leases.

use mio_proto::{LeaseMode, Message, PolicyBlocked, TargetBound, TargetKind, INVALID_ID};

use super::super::{error_message, Broker, OutgoingMessage};
use crate::error::CoreError;
use crate::seat::SeatLifecycle;

impl Broker {
    pub(in crate::broker) fn handle_bind_target(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: mio_proto::BindTarget,
    ) -> Vec<OutgoingMessage> {
        let Some((workspace_id, prev_target)) = self
            .seats
            .get(&req.seat_id)
            .filter(|seat| seat.session_id == session_id)
            .map(|seat| (seat.workspace_id, seat.bound_target.clone()))
        else {
            let err = CoreError::UnknownHandle(format!("seat {}", req.seat_id));
            return vec![error_message(session_id, req_seq, req.seat_id, &err)];
        };
        let prev_window = prev_target.as_ref().and_then(|target| target.window_id);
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

        let target_changed =
            req.target_kind == TargetKind::None || prev_window != probe.target.window_id;
        if target_changed {
            if prev_target.is_some() {
                self.execute_dead_man_release(req.seat_id);
            }
            if let Some(old_win) = prev_window {
                self.leases.release_seat_window(req.seat_id, old_win);
                self.region_locks.release_seat_window(req.seat_id, old_win);
            }
        } else if req.lease_mode == LeaseMode::None {
            if let Some(old_win) = prev_window {
                self.leases.release_seat_window(req.seat_id, old_win);
            }
        }

        let emergency_stopped = self.arbitrator.is_emergency_stopped();
        let Some(seat) = self.seats.get_mut(&req.seat_id) else {
            return out;
        };
        let granted_caps = seat.base_caps & probe.capabilities;
        seat.bound_target = if req.target_kind == TargetKind::None {
            None
        } else {
            Some(probe.target)
        };
        seat.resolved_tier = probe.suggested_tier;
        seat.lease_id = lease_id;
        if !emergency_stopped && seat.lifecycle != SeatLifecycle::Yielded {
            seat.lifecycle = SeatLifecycle::Active;
        }
        let yielded = seat.lifecycle == SeatLifecycle::Yielded;
        seat.granted_caps = granted_caps;
        self.blocked_reasons.remove(&req.seat_id);
        self.overlay.update_status(req.seat_id, yielded, false);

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
}
