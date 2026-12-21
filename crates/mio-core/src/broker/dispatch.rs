use mio_proto::{
    DeliveryTier, DeliveryTierChanged, InputOp, Message, PolicyBlocked, PolicyReason,
    TierChangeReason, SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK,
};

use super::helpers::{count_rate_units, probe_policy_if_unbound, try_recover_policy_blocked};
use super::{error_message, Broker, OutgoingMessage};
use crate::backend::{BoundTarget, DispatchContext};
use crate::error::CoreError;
use crate::seat::SeatLifecycle;

impl Broker {
    pub(super) fn handle_submit_frame(
        &mut self,
        session_id: u32,
        req_seq: u32,
        frame: mio_proto::InputFrame,
        now_ns: u64,
    ) -> Vec<OutgoingMessage> {
        let seat_id = frame.seat_id;
        let Some(seat_snapshot) = self
            .seats
            .get(&seat_id)
            .filter(|seat| seat.session_id == session_id)
        else {
            let err = CoreError::UnknownHandle(format!("seat {seat_id}"));
            return vec![error_message(session_id, req_seq, seat_id, &err)];
        };
        let lifecycle = seat_snapshot.lifecycle;
        let workspace_id = seat_snapshot.workspace_id;
        if let Err(err) = frame.validate() {
            let err = CoreError::InvalidPayload(err.to_string());
            return vec![error_message(session_id, req_seq, seat_id, &err)];
        }
        match lifecycle {
            SeatLifecycle::Yielded => {
                let err = CoreError::SeatYielded;
                return vec![error_message(session_id, req_seq, seat_id, &err)];
            }
            SeatLifecycle::PolicyBlocked => {
                if !try_recover_policy_blocked(self, seat_id, &frame.ops) {
                    let reason = self
                        .blocked_reasons
                        .get(&seat_id)
                        .copied()
                        .unwrap_or(PolicyReason::SensitiveApp);
                    let err = CoreError::PolicyBlocked(reason);
                    return vec![error_message(session_id, req_seq, seat_id, &err)];
                }
            }
            SeatLifecycle::Created | SeatLifecycle::Active => {}
        }

        if let Some(blocked) = probe_policy_if_unbound(self, seat_id, &frame.ops) {
            let window_id = blocked.target.window_id.unwrap_or(0);
            let reason = blocked.policy_reason.unwrap_or(PolicyReason::SensitiveApp);
            self.mark_policy_blocked(seat_id, reason, None, window_id);
            let err = CoreError::PolicyBlocked(reason);
            return vec![
                OutgoingMessage::event(
                    session_id,
                    Message::PolicyBlocked(PolicyBlocked {
                        seat_id,
                        window_id,
                        policy_reason: reason,
                    }),
                ),
                error_message(session_id, req_seq, seat_id, &err),
            ];
        }

        let bound_window = self
            .seats
            .get(&seat_id)
            .and_then(|s| s.bound_target.as_ref())
            .and_then(|target| target.window_id);
        if let Some(window_id) = bound_window {
            if let Err(holder) = self.leases.check_write_access(seat_id, window_id) {
                let err = CoreError::LeaseContested(holder);
                return vec![error_message(session_id, req_seq, seat_id, &err)];
            }
            let (cx, cy) = self
                .seats
                .get(&seat_id)
                .map_or((0.0, 0.0), |seat| (seat.cursor_x, seat.cursor_y));
            if let Err(holder) = self.check_region_access(seat_id, window_id, &frame.ops, cx, cy) {
                let err = CoreError::LeaseContested(holder);
                return vec![error_message(session_id, req_seq, seat_id, &err)];
            }
        }

        let (pointer_frames, key_events) = count_rate_units(&frame.ops);
        if pointer_frames > 0 || key_events > 0 {
            let allowed = self.seats.get_mut(&seat_id).is_some_and(|seat| {
                seat.rate_limiter
                    .try_consume(now_ns, pointer_frames, key_events)
            });
            if !allowed {
                let err = CoreError::RateLimited;
                return vec![error_message(session_id, req_seq, seat_id, &err)];
            }
        }

        let seat = match self.seats.get(&seat_id) {
            Some(seat) => seat,
            None => return Vec::new(),
        };
        let previous_tier = seat.resolved_tier;
        let bound_target = seat
            .bound_target
            .clone()
            .unwrap_or_else(BoundTarget::workspace_wide);
        let ctx = DispatchContext {
            session_id,
            seat_id,
            workspace_id,
            allow_serialized_fallback: seat.flags & SEAT_FLAG_ALLOW_SERIALIZED_FALLBACK != 0,
            bound_target: &bound_target,
            resolved_tier: previous_tier,
            cursor_region_id: seat.cursor_region_id,
            cursor_x: seat.cursor_x,
            cursor_y: seat.cursor_y,
        };
        let outcome = match self.backend.dispatch_frame(&ctx, &frame.ops) {
            Ok(outcome) => outcome,
            Err(err) => {
                return vec![error_message(
                    session_id,
                    req_seq,
                    seat_id,
                    &CoreError::from(err),
                )]
            }
        };

        let mut tier_event = None;
        if let Some(seat) = self.seats.get_mut(&seat_id) {
            for op in &frame.ops {
                seat.dead_man.record_op(op);
            }
            seat.cursor_region_id = outcome.new_cursor_region_id;
            seat.cursor_x = outcome.new_cursor_x;
            seat.cursor_y = outcome.new_cursor_y;
            if seat.lifecycle == SeatLifecycle::Created {
                seat.lifecycle = SeatLifecycle::Active;
            }
            if seat.resolved_tier != outcome.applied_tier {
                seat.resolved_tier = outcome.applied_tier;
                tier_event = Some(DeliveryTierChanged {
                    seat_id,
                    window_id: bound_target.window_id.unwrap_or(0),
                    new_tier: outcome.applied_tier,
                    reason: tier_change_reason(outcome.applied_tier),
                });
            }
        }
        let buttons = self
            .seats
            .get(&seat_id)
            .map_or(0, |seat| seat.dead_man.active_buttons());
        self.overlay.update_cursor(
            seat_id,
            outcome.new_cursor_region_id,
            outcome.new_cursor_x,
            outcome.new_cursor_y,
            buttons,
        );
        for op in &frame.ops {
            if let InputOp::OverlayAnnotate {
                kind,
                x,
                y,
                w,
                h,
                ttl_ms,
                text,
            } = op
            {
                self.overlay.annotate(
                    seat_id,
                    outcome.new_cursor_region_id,
                    *kind,
                    *x,
                    *y,
                    *w,
                    *h,
                    *ttl_ms,
                    text,
                );
            }
        }

        self.record_audit(
            now_ns,
            session_id,
            seat_id,
            &bound_target,
            outcome.applied_tier,
            &frame.ops,
        );
        let ack = mio_proto::FrameAck {
            seat_id,
            frame_seq: frame.frame_seq,
            applied_tier: outcome.applied_tier,
            latency_us: outcome.dispatch_latency_us,
            status: 0,
        };
        let mut out = Vec::with_capacity(2);
        if let Some(event) = tier_event {
            out.push(OutgoingMessage::event(
                session_id,
                Message::DeliveryTierChanged(event),
            ));
        }
        out.push(OutgoingMessage::response(
            session_id,
            req_seq,
            Message::FrameAck(ack),
        ));
        out
    }
}

fn tier_change_reason(tier: DeliveryTier) -> TierChangeReason {
    if tier == DeliveryTier::BlockedByPolicy {
        TierChangeReason::PolicyEnforced
    } else {
        TierChangeReason::FallbackActivated
    }
}
