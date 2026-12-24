//! Broker handlers for lease transfer, region locks, and region access checks.

use mio_proto::{
    AcquireRegionLock, InputOp, Message, RegionLockAck, TargetBound, TargetKind, TransferLease,
    INVALID_ID,
};

use super::{error_message, Broker, OutgoingMessage};
use crate::backend::BoundTarget;
use crate::error::CoreError;
use crate::seat::SeatLifecycle;

impl Broker {
    pub(super) fn handle_transfer_lease(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: TransferLease,
    ) -> Vec<OutgoingMessage> {
        let Some(from_workspace) = self
            .seats
            .get(&req.from_seat_id)
            .filter(|seat| seat.session_id == session_id)
            .map(|seat| seat.workspace_id)
        else {
            let err = CoreError::UnknownHandle(format!("seat {}", req.from_seat_id));
            return vec![error_message(session_id, req_seq, req.from_seat_id, &err)];
        };
        let Some((to_workspace, to_base_caps, to_resolved_tier, to_had_target, to_old_win)) =
            self.seats.get(&req.to_seat_id).map(|seat| {
                (
                    seat.workspace_id,
                    seat.base_caps,
                    seat.resolved_tier,
                    seat.bound_target.is_some(),
                    seat.bound_target
                        .as_ref()
                        .and_then(|target| target.window_id),
                )
            })
        else {
            let err = CoreError::UnknownHandle(format!("seat {}", req.to_seat_id));
            return vec![error_message(session_id, req_seq, req.to_seat_id, &err)];
        };
        if from_workspace != to_workspace {
            let err = CoreError::InvalidPayload(
                "cannot transfer window lease across different workspaces".to_owned(),
            );
            return vec![error_message(session_id, req_seq, req.from_seat_id, &err)];
        }
        if let Err(conflict) = self.leases.holds_exclusive(req.from_seat_id, req.window_id) {
            let err = CoreError::LeaseContested(conflict.holder());
            return vec![error_message(session_id, req_seq, req.from_seat_id, &err)];
        }

        self.execute_dead_man_release(req.from_seat_id);
        if req.from_seat_id != req.to_seat_id && to_old_win != Some(req.window_id) {
            if to_had_target {
                self.execute_dead_man_release(req.to_seat_id);
            }
            self.leases.release_seat(req.to_seat_id);
            if let Some(old_win) = to_old_win {
                self.region_locks
                    .release_seat_window(req.to_seat_id, old_win);
            }
        }
        let lease_id =
            match self
                .leases
                .transfer_exclusive(req.from_seat_id, req.to_seat_id, req.window_id)
            {
                Ok(lease_id) => lease_id,
                Err(conflict) => {
                    let err = CoreError::LeaseContested(conflict.holder());
                    return vec![error_message(session_id, req_seq, req.from_seat_id, &err)];
                }
            };

        let mut bound_target = BoundTarget {
            kind: TargetKind::WindowId,
            window_id: Some(req.window_id),
            pid: None,
            cdp_url: None,
        };
        let mut resolved_tier = to_resolved_tier;
        if let Some(from) = self.seats.get(&req.from_seat_id) {
            if let Some(target) = from
                .bound_target
                .as_ref()
                .filter(|target| target.window_id == Some(req.window_id))
            {
                bound_target = target.clone();
                resolved_tier = from.resolved_tier;
            }
        }
        if let Some(from) = self.seats.get_mut(&req.from_seat_id) {
            from.lease_id = INVALID_ID;
        }
        let emergency_stopped = self.arbitrator.is_emergency_stopped();
        let granted_caps = to_base_caps;
        let mut to_yielded = false;
        if let Some(to) = self.seats.get_mut(&req.to_seat_id) {
            to.bound_target = Some(bound_target);
            to.lease_id = lease_id;
            to.resolved_tier = resolved_tier;
            to.granted_caps = granted_caps;
            if !emergency_stopped && to.lifecycle != SeatLifecycle::Yielded {
                to.lifecycle = SeatLifecycle::Active;
            }
            to_yielded = to.lifecycle == SeatLifecycle::Yielded;
        }
        self.blocked_reasons.remove(&req.to_seat_id);
        self.overlay
            .update_status(req.to_seat_id, to_yielded, false);
        vec![OutgoingMessage::response(
            session_id,
            req_seq,
            Message::TargetBound(TargetBound {
                seat_id: req.to_seat_id,
                resolved_tier,
                granted_caps,
                lease_id,
            }),
        )]
    }

    pub(super) fn handle_acquire_region_lock(
        &mut self,
        session_id: u32,
        req_seq: u32,
        req: AcquireRegionLock,
    ) -> Vec<OutgoingMessage> {
        let owned = self
            .seats
            .get(&req.seat_id)
            .is_some_and(|seat| seat.session_id == session_id);
        if !owned {
            let err = CoreError::UnknownHandle(format!("seat {}", req.seat_id));
            return vec![error_message(session_id, req_seq, req.seat_id, &err)];
        }
        match self
            .region_locks
            .acquire(req.seat_id, req.window_id, req.rect)
        {
            Ok(lock_id) => vec![OutgoingMessage::response(
                session_id,
                req_seq,
                Message::RegionLockAck(RegionLockAck {
                    seat_id: req.seat_id,
                    window_id: req.window_id,
                    lock_id,
                }),
            )],
            Err(holder) => {
                let err = CoreError::LeaseContested(holder);
                vec![error_message(session_id, req_seq, req.seat_id, &err)]
            }
        }
    }

    pub(super) fn check_region_access(
        &self,
        seat_id: u32,
        window_id: u64,
        ops: &[InputOp],
        cursor_x: f32,
        cursor_y: f32,
    ) -> Result<(), u32> {
        let (mut cur_x, mut cur_y) = (cursor_x, cursor_y);
        for op in ops {
            let (x, y) = match op {
                InputOp::PointerMoveAbs { x, y, .. } => {
                    cur_x = *x;
                    cur_y = *y;
                    (cur_x, cur_y)
                }
                InputOp::PointerMoveRel { dx, dy } => {
                    cur_x += *dx;
                    cur_y += *dy;
                    (cur_x, cur_y)
                }
                InputOp::TouchContact { x, y, .. } => (*x, *y),
                InputOp::PointerButton { .. } | InputOp::PointerScroll { .. } => (cur_x, cur_y),
                _ => continue,
            };
            self.region_locks
                .check_point_access(seat_id, window_id, x as i32, y as i32)?;
        }
        Ok(())
    }
}
