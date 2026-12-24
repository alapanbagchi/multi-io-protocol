//! Shared broker helpers for audit recording, policy probes, rate units, and dead-man flushes.

use mio_proto::{DeliveryTier, InputOp, Message, PolicyReason, INVALID_ID};

use super::{error_message, Broker, OutgoingMessage};
use crate::audit::{summarize_ops, AuditEntry};
use crate::backend::{BoundTarget, OverlaySink, PlatformBackend};
use crate::error::CoreError;
use crate::seat::{SeatLifecycle, SeatState};

impl Broker {
    pub(super) fn unexpected_direction(session_id: u32, req_seq: u32) -> Vec<OutgoingMessage> {
        let err = CoreError::InvalidPayload("unexpected message direction".to_owned());
        vec![error_message(session_id, req_seq, INVALID_ID, &err)]
    }

    pub(super) fn record_audit(
        &mut self,
        timestamp_ns: u64,
        session_id: u32,
        seat_id: u32,
        target: &BoundTarget,
        delivery_tier: DeliveryTier,
        ops: &[InputOp],
    ) {
        self.audit.push(AuditEntry {
            timestamp_ns,
            session_id,
            seat_id,
            target_app: target_label(target),
            delivery_tier,
            op_summary: summarize_ops(ops, self.config.privacy_redact),
        });
    }

    pub(super) fn handle_list_workspaces(
        &self,
        session_id: u32,
        req_seq: u32,
    ) -> Vec<OutgoingMessage> {
        match self.backend.list_workspaces() {
            Ok(workspaces) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::WorkspaceList(mio_proto::WorkspaceList { workspaces }),
            )],
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                INVALID_ID,
                &CoreError::from(err),
            )],
        }
    }

    pub(super) fn handle_list_windows(
        &self,
        session_id: u32,
        req_seq: u32,
        workspace_id: u32,
    ) -> Vec<OutgoingMessage> {
        match self.backend.list_windows(workspace_id) {
            Ok(windows) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::WindowList(mio_proto::WindowList { windows }),
            )],
            Err(err) => vec![error_message(
                session_id,
                req_seq,
                INVALID_ID,
                &CoreError::from(err),
            )],
        }
    }
}

pub(super) struct BlockedProbe {
    pub(super) target: BoundTarget,
    pub(super) policy_reason: Option<PolicyReason>,
}

pub(super) fn probe_policy_if_unbound(
    broker: &Broker,
    seat_id: u32,
    ops: &[InputOp],
) -> Option<BlockedProbe> {
    let seat = broker.seats.get(&seat_id)?;
    if seat.bound_target.is_some() {
        return None;
    }
    let (region_id, x, y) = first_pointer_coordinate(seat, ops)?;
    let probe = broker
        .backend
        .probe_point(seat.workspace_id, region_id, x, y)?;
    match broker.policy.evaluate(&probe.security) {
        Ok(()) => None,
        Err(reason) => Some(BlockedProbe {
            target: probe.target,
            policy_reason: Some(reason),
        }),
    }
}

pub(super) fn try_recover_policy_blocked(
    broker: &mut Broker,
    seat_id: u32,
    ops: &[InputOp],
) -> bool {
    let unbound = match broker
        .seats
        .get(&seat_id)
        .and_then(|seat| seat.bound_target.as_ref())
    {
        None => true,
        Some(target) => target.kind == mio_proto::TargetKind::None,
    };
    let pointer_only = !ops.is_empty()
        && ops.iter().all(|op| {
            matches!(
                op,
                InputOp::PointerMoveAbs { .. } | InputOp::PointerMoveRel { .. }
            )
        });
    if !(unbound && pointer_only && probe_policy_if_unbound(broker, seat_id, ops).is_none()) {
        return false;
    }
    broker.blocked_reasons.remove(&seat_id);
    if let Some(seat) = broker.seats.get_mut(&seat_id) {
        seat.lifecycle = SeatLifecycle::Active;
        seat.resolved_tier = DeliveryTier::SyntheticPointer;
    }
    broker.overlay.update_status(seat_id, false, false);
    true
}

pub(super) fn next_id(counter: &mut u32) -> u32 {
    let id = *counter;
    *counter = counter.wrapping_add(1).max(1);
    id
}

pub(super) fn count_rate_units(ops: &[InputOp]) -> (u32, u32) {
    let mut pointer_frames = 0u32;
    let mut key_events = 0u32;
    for op in ops {
        match op {
            InputOp::PointerMoveAbs { .. }
            | InputOp::PointerMoveRel { .. }
            | InputOp::PointerButton { .. }
            | InputOp::PointerScroll { .. }
            | InputOp::TouchContact { .. } => pointer_frames = 1,
            InputOp::KeyEvent { .. } | InputOp::TextCommit { .. } => {
                key_events = key_events.saturating_add(1);
            }
            InputOp::SemanticAction { .. } | InputOp::OverlayAnnotate { .. } => {}
        }
    }
    (pointer_frames, key_events)
}

pub(super) fn first_pointer_coordinate(
    seat: &SeatState,
    ops: &[InputOp],
) -> Option<(u32, f32, f32)> {
    for op in ops {
        match op {
            InputOp::PointerMoveAbs { region_id, x, y } => return Some((*region_id, *x, *y)),
            InputOp::TouchContact {
                region_id, x, y, ..
            } => return Some((*region_id, *x, *y)),
            _ => {}
        }
    }
    if seat.cursor_region_id != 0 {
        Some((seat.cursor_region_id, seat.cursor_x, seat.cursor_y))
    } else {
        None
    }
}

pub(super) fn target_label(target: &BoundTarget) -> String {
    if let Some(url) = &target.cdp_url {
        format!("cdp:{url}")
    } else if let Some(pid) = target.pid {
        format!("pid:{pid}")
    } else if let Some(window_id) = target.window_id {
        format!("window:{window_id}")
    } else {
        "workspace".to_owned()
    }
}

pub(super) fn flush_dead_man(
    backend: &dyn PlatformBackend,
    overlay: &dyn OverlaySink,
    seat: &mut SeatState,
) {
    let release_ops = seat.dead_man.drain_release_ops();
    if !release_ops.is_empty() {
        let target = seat
            .bound_target
            .clone()
            .unwrap_or_else(BoundTarget::workspace_wide);
        if let Err(err) =
            backend.release_inputs(seat.seat_id, seat.workspace_id, &target, &release_ops)
        {
            tracing::warn!(
                seat_id = seat.seat_id,
                error = %err,
                "failed to release held inputs"
            );
        }
    }
    overlay.update_cursor(
        seat.seat_id,
        seat.cursor_region_id,
        seat.cursor_x,
        seat.cursor_y,
        seat.dead_man.active_buttons(),
    );
}
