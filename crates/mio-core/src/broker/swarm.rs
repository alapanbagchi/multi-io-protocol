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
        let owns_from = self
            .seats
            .get(&req.from_seat_id)
            .is_some_and(|seat| seat.session_id == session_id);
        if !owns_from {
            let err = CoreError::UnknownHandle(format!("seat {}", req.from_seat_id));
            return vec![error_message(session_id, req_seq, req.from_seat_id, &err)];
        }
        let Some(to_seat) = self.seats.get(&req.to_seat_id) else {
            let err = CoreError::UnknownHandle(format!("seat {}", req.to_seat_id));
            return vec![error_message(session_id, req_seq, req.to_seat_id, &err)];
        };
        let granted_caps = to_seat.granted_caps;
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
        let mut resolved_tier = to_seat.resolved_tier;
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
        if let Some(to) = self.seats.get_mut(&req.to_seat_id) {
            to.bound_target = Some(bound_target);
            to.lease_id = lease_id;
            to.resolved_tier = resolved_tier;
            to.lifecycle = SeatLifecycle::Active;
        }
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
        for op in ops {
            let (x, y) = match op {
                InputOp::PointerMoveAbs { x, y, .. } | InputOp::TouchContact { x, y, .. } => {
                    (*x, *y)
                }
                InputOp::PointerButton { .. } => (cursor_x, cursor_y),
                _ => continue,
            };
            self.region_locks
                .check_point_access(seat_id, window_id, x as i32, y as i32)?;
        }
        Ok(())
    }
}
