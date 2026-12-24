//! Broker handlers for human activity, arbitration ticks, emergency stop, and preemption.

use std::sync::Arc;

use mio_proto::{
    DeliveryTier, HumanActivity, HumanActivityKind, Message, PolicyReason, SeatResume, SeatYield,
    YieldReason, INVALID_ID, SEAT_FLAG_AUTO_RESUME,
};

use super::helpers::flush_dead_man;
use super::{Broker, OutgoingMessage};
use crate::backend::BoundTarget;
use crate::lease::LeaseAcquireResult;
use crate::seat::SeatLifecycle;

impl Broker {
    /// Records human activity and yields active shared-desktop seats.
    pub fn on_human_activity(
        &mut self,
        workspace_id: u32,
        kind: HumanActivityKind,
        region_id: u32,
        x: f32,
        y: f32,
        now_ns: u64,
    ) -> Vec<OutgoingMessage> {
        let shared = self.arbitrator.config().shared_desktop_workspace_id;
        if workspace_id == shared {
            self.arbitrator.record_human_activity(now_ns);
        }
        let mut out = Vec::new();
        let activity = Message::HumanActivity(HumanActivity {
            workspace_id,
            kind,
            region_id,
            x,
            y,
        });
        let session_ids: Vec<u32> = self.sessions.keys().copied().collect();
        for session_id in session_ids {
            out.push(OutgoingMessage::event(session_id, activity.clone()));
        }
        if workspace_id != shared {
            return out;
        }

        let resume_after_ms = self.arbitrator.resume_after_ms(now_ns);
        let seat_ids: Vec<u32> = self
            .seats
            .values()
            .filter(|seat| seat.workspace_id == shared && seat.lifecycle == SeatLifecycle::Active)
            .map(|seat| seat.seat_id)
            .collect();
        for seat_id in seat_ids {
            self.execute_dead_man_release(seat_id);
            let session_id = if let Some(seat) = self.seats.get_mut(&seat_id) {
                seat.lifecycle = SeatLifecycle::Yielded;
                seat.session_id
            } else {
                continue;
            };
            self.overlay.update_status(seat_id, true, false);
            out.push(OutgoingMessage::event(
                session_id,
                Message::SeatYield(SeatYield {
                    seat_id,
                    reason: YieldReason::HumanPreempt,
                    resume_after_ms,
                }),
            ));
        }
        out
    }

    /// Periodic housekeeping: heartbeat reaping and auto-resume.
    pub fn tick(&mut self, now_ns: u64) -> Vec<OutgoingMessage> {
        let mut out = self.reap_expired_sessions(now_ns);

        if !self.arbitrator.is_emergency_stopped() && self.arbitrator.can_resume(now_ns) {
            let seat_ids: Vec<u32> = self
                .seats
                .values()
                .filter(|seat| {
                    seat.lifecycle == SeatLifecycle::Yielded
                        && seat.flags & SEAT_FLAG_AUTO_RESUME != 0
                })
                .map(|seat| seat.seat_id)
                .collect();
            for seat_id in seat_ids {
                let Some(session_id) = self.seats.get_mut(&seat_id).map(|seat| {
                    seat.lifecycle = SeatLifecycle::Active;
                    seat.session_id
                }) else {
                    continue;
                };
                self.overlay.update_status(seat_id, false, false);
                out.push(OutgoingMessage::event(
                    session_id,
                    Message::SeatResume(SeatResume { seat_id }),
                ));
            }
        }
        out
    }

    /// Global kill-switch: release every seat, clear overlays, broadcast stop.
    pub fn trigger_emergency_stop(&mut self, _now_ns: u64) -> Vec<OutgoingMessage> {
        self.arbitrator.trigger_emergency_stop();
        let seat_ids: Vec<u32> = self.seats.keys().copied().collect();
        for seat_id in seat_ids {
            self.execute_dead_man_release(seat_id);
            self.leases.release_seat(seat_id);
            if let Some(seat) = self.seats.get_mut(&seat_id) {
                seat.lifecycle = SeatLifecycle::Yielded;
                seat.lease_id = INVALID_ID;
            }
        }
        self.overlay.clear_all();
        let session_ids: Vec<u32> = self.sessions.keys().copied().collect();
        session_ids
            .into_iter()
            .map(|session_id| OutgoingMessage::event(session_id, Message::EmergencyStop))
            .collect()
    }

    /// Clears the global emergency stop and resumes all yielded seats.
    pub fn reset_emergency_stop(&mut self) -> Vec<OutgoingMessage> {
        self.arbitrator.reset_emergency_stop();
        let mut out = Vec::new();
        let seat_ids: Vec<u32> = self
            .seats
            .values()
            .filter(|seat| seat.lifecycle == SeatLifecycle::Yielded)
            .map(|seat| seat.seat_id)
            .collect();
        for seat_id in seat_ids {
            let Some(seat) = self.seats.get_mut(&seat_id) else {
                continue;
            };
            seat.lifecycle = SeatLifecycle::Active;
            let session_id = seat.session_id;
            let overlay = seat.overlay.clone();
            let (region_id, x, y) = (seat.cursor_region_id, seat.cursor_x, seat.cursor_y);
            let buttons = seat.dead_man.active_buttons();
            self.overlay.upsert_seat(seat_id, &overlay);
            self.overlay.update_status(seat_id, false, false);
            self.overlay
                .update_cursor(seat_id, region_id, x, y, buttons);
            out.push(OutgoingMessage::event(
                session_id,
                Message::SeatResume(SeatResume { seat_id }),
            ));
        }
        out
    }

    pub(super) fn execute_dead_man_release(&mut self, seat_id: u32) {
        let backend = Arc::clone(&self.backend);
        let overlay = Arc::clone(&self.overlay);
        if let Some(seat) = self.seats.get_mut(&seat_id) {
            flush_dead_man(backend.as_ref(), overlay.as_ref(), seat);
        }
    }

    pub(super) fn handle_preemption(
        &mut self,
        result: &LeaseAcquireResult,
        out: &mut Vec<OutgoingMessage>,
    ) {
        for &victim_seat in &result.evicted_seat_ids {
            let victim_session = self.seats.get(&victim_seat).map(|seat| seat.session_id);
            self.execute_dead_man_release(victim_seat);
            if let Some(seat) = self.seats.get_mut(&victim_seat) {
                seat.lifecycle = SeatLifecycle::Yielded;
                seat.lease_id = INVALID_ID;
            }
            self.overlay.update_status(victim_seat, true, false);
            if let Some(victim_session) = victim_session {
                out.push(OutgoingMessage::event(
                    victim_session,
                    Message::SeatYield(SeatYield {
                        seat_id: victim_seat,
                        reason: YieldReason::LeaseRevoked,
                        resume_after_ms: 0,
                    }),
                ));
            }
        }
    }

    pub(super) fn mark_policy_blocked(
        &mut self,
        seat_id: u32,
        reason: PolicyReason,
        target: Option<BoundTarget>,
        _window_id: u64,
    ) {
        self.execute_dead_man_release(seat_id);
        self.leases.release_seat(seat_id);
        if let Some(seat) = self.seats.get_mut(&seat_id) {
            seat.lifecycle = SeatLifecycle::PolicyBlocked;
            seat.resolved_tier = DeliveryTier::BlockedByPolicy;
            if let Some(target) = target {
                seat.bound_target = Some(target);
            }
            seat.lease_id = INVALID_ID;
        }
        self.blocked_reasons.insert(seat_id, reason);
        self.overlay.update_status(seat_id, false, true);
    }
}
