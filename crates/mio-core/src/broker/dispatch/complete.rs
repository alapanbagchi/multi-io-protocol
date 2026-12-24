//! Post-dispatch seat state updates, overlay notifications, audit, and framing.

use mio_proto::{
    DeliveryTier, DeliveryTierChanged, InputFrame, InputOp, Message, TierChangeReason,
};

use crate::backend::{BoundTarget, DispatchOutcome, OverlayAnnotation};
use crate::broker::{Broker, OutgoingMessage};
use crate::seat::SeatLifecycle;

pub(super) fn complete_dispatch(
    broker: &mut Broker,
    session_id: u32,
    req_seq: u32,
    now_ns: u64,
    frame: &InputFrame,
    bound_target: &BoundTarget,
    outcome: DispatchOutcome,
) -> Vec<OutgoingMessage> {
    let seat_id = frame.seat_id;
    let mut tier_event = None;
    if let Some(seat) = broker.seats.get_mut(&seat_id) {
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
    let buttons = broker
        .seats
        .get(&seat_id)
        .map_or(0, |seat| seat.dead_man.active_buttons());
    broker.overlay.update_cursor(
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
            broker.overlay.annotate(OverlayAnnotation {
                seat_id,
                region_id: outcome.new_cursor_region_id,
                kind: *kind,
                x: *x,
                y: *y,
                w: *w,
                h: *h,
                ttl_ms: *ttl_ms,
                text,
            });
        }
    }

    broker.record_audit(
        now_ns,
        session_id,
        seat_id,
        bound_target,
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

fn tier_change_reason(tier: DeliveryTier) -> TierChangeReason {
    if tier == DeliveryTier::BlockedByPolicy {
        TierChangeReason::PolicyEnforced
    } else {
        TierChangeReason::FallbackActivated
    }
}
